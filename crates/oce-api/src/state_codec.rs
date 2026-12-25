//! The bytes of a state snapshot (format revision 1): how a checkpoint is written into them, and
//! the walk that admits them again.
//!
//! The frame is `state_framing.rs`'s. The body is, in order: the declared frame period (its bits,
//! or eight zero bytes for none), the program identity, the placement, the model id, model time, a
//! flag and the previous time, the connector values under a count, the state words under a count,
//! the skipped total and four reserved zero bytes. No authored name is in it except the model id,
//! which is cut and which only messages use. The values follow the connector order of the
//! program's manifest and the words its state slots, so an equal identity fixes which is which.
//!
//! **The length follows the program, never the run.** Every value takes the bytes its connector's
//! type fixes, and the previous time takes its place before the first frame too. So a program
//! record can state the length ([`snapshot_len`]) before anything is captured.
//!
//! **The walk ([`read_snapshot`]) only borrows.** It bounds every length before it uses it, checks
//! every sum, and allocates nothing but the text of a refusal, so hostile bytes cost their own
//! length and no more. It knows no program: whether the counts, the types and the ordinals belong
//! to the engine that restores is that engine's question.

use std::ops::{Range, RangeInclusive};

use oce_blocks::FramePeriod;
use oce_model::{Value, ValueType};

use crate::program_identity::ProgramIdentity;
use crate::state::{EXECUTION_ABI_REVISION, EngineStateError};
use crate::state_checkpoint::EngineCheckpoint;
use crate::state_framing::{HEADER_BYTES, STATE_SNAPSHOT, TRAILER_BYTES};
use crate::state_snapshot::StatePortability;
use crate::state_wire::{NoAllocation, Reader, Sink, Writer};

/// The bytes every snapshot has: all but the texts of a target-bound placement with their lengths,
/// the model id's text, the values and the words.
const FIXED_BYTES: usize = 132;
/// The bytes of a length in front of a text.
const TEXT_LENGTH_BYTES: usize = 4;
/// The most a snapshot holds of the model id.
pub(crate) const MODEL_ID_BYTES: usize = 256;
/// The bytes the name of an architecture or of an operating system may take.
const PLACEMENT_TEXT_BYTES: RangeInclusive<usize> = 1..=32;
/// The shortest connector value: a tag and a Boolean.
const SHORTEST_VALUE_BYTES: usize = 2;
/// What follows the state words: the skipped total and the reserved flags.
const TAIL_BYTES: u64 = 8 + 4;

const REAL: u8 = 0;
const INTEGER: u8 = 1;
const BOOLEAN: u8 = 2;
/// 3 is the tag of a String in a manifest. No connector value has it.
const ENUM: u8 = 4;

/// The start of `text` that takes at most `most` bytes and ends between two characters.
pub(crate) fn cut_text(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The bytes a connector of type `value_type` takes in every snapshot, or `None` for a String,
/// which no snapshot carries.
pub(crate) fn value_len(value_type: ValueType) -> Option<usize> {
    match value_type {
        ValueType::Real | ValueType::Integer => Some(1 + 8),
        ValueType::Boolean => Some(SHORTEST_VALUE_BYTES),
        ValueType::Enum(_) => Some(1 + 4),
        ValueType::String => None,
    }
}

/// The length of every snapshot of a program with this placement and model id, whose connector
/// values take `values` bytes and whose state is `words` words.
pub(crate) fn snapshot_len(
    placement: &StatePortability,
    model_id: &str,
    values: usize,
    words: usize,
) -> usize {
    let placement = match placement {
        StatePortability::Portable => 0,
        StatePortability::TargetBound { arch, os } => 2 * TEXT_LENGTH_BYTES + arch.len() + os.len(),
    };
    (FIXED_BYTES + placement + cut_text(model_id, MODEL_ID_BYTES).len())
        .saturating_add(values)
        .saturating_add(words.saturating_mul(8))
}

/// Write the snapshot of `checkpoint` into `out`, which has exactly the length its program fixes,
/// and walk what was written. It allocates nothing.
///
/// # Errors
/// [`EngineStateError::MalformedSnapshot`] and [`EngineStateError::IneligibleModel`] for state that
/// is not of the program's shape, or that the walk refuses. An engine captures neither.
pub(crate) fn write_snapshot(
    checkpoint: &EngineCheckpoint,
    out: &mut [u8],
) -> Result<SnapshotParts, EngineStateError> {
    let body_end = out.len().saturating_sub(TRAILER_BYTES);
    let (framed, trailer) = out.split_at_mut(body_end);
    let mut writer = Writer::over(&mut *framed);
    crate::state_framing::write_header(
        &mut writer,
        &STATE_SNAPSHOT,
        EXECUTION_ABI_REVISION,
        body_end.saturating_sub(HEADER_BYTES),
    );
    write_body(&mut writer, checkpoint)?;
    let written = writer.position();
    if written != body_end {
        return malformed(
            written as u64,
            "the state does not take the length its program fixes",
        );
    }
    trailer.copy_from_slice(&crate::state_framing::trailer(framed));
    read_snapshot(out)
}

fn write_body<S: Sink>(
    writer: &mut Writer<S>,
    checkpoint: &EngineCheckpoint,
) -> Result<(), EngineStateError> {
    let program = &checkpoint.program;
    // Zero is not a period, so all zero bits are free to mean that none was declared.
    writer.u64(
        program
            .frame_period
            .map_or(0, |period| period.seconds().to_bits()),
    );
    writer.bytes(program.identity.digest());
    match &program.placement {
        StatePortability::Portable => writer.u8(0),
        StatePortability::TargetBound { arch, os } => {
            writer.u8(1);
            writer.string(arch)?;
            writer.string(os)?;
        }
    }
    writer.string(cut_text(program.model_id.as_str(), MODEL_ID_BYTES))?;
    writer.u64(checkpoint.state_t.to_bits());
    writer.u8(u8::from(checkpoint.prev_t.is_some()));
    writer.u64(checkpoint.prev_t.map_or(0, f64::to_bits));
    let count = program.connector_count();
    writer.u32(u32::try_from(count).map_err(|_| crate::state::too_large(count))?);
    for (dense, value) in program.in_manifest_order(&checkpoint.values) {
        match value {
            Some(Value::Real(value)) => {
                writer.u8(REAL);
                writer.u64(value.to_bits());
            }
            Some(Value::Integer(value)) => {
                writer.u8(INTEGER);
                writer.i64(*value);
            }
            Some(Value::Boolean(value)) => {
                writer.u8(BOOLEAN);
                writer.u8(u8::from(*value));
            }
            Some(Value::Enum { ordinal, .. }) => {
                writer.u8(ENUM);
                writer.u32(*ordinal);
            }
            Some(Value::String(_)) | None => {
                return Err(EngineStateError::IneligibleModel {
                    subject: format!("connector#{dense}"),
                    detail: "connector has no value a snapshot carries".into(),
                });
            }
        }
    }
    writer.u64(checkpoint.words.len() as u64);
    for word in &checkpoint.words {
        writer.u64(*word);
    }
    writer.u64(checkpoint.skipped.to_bits());
    writer.u32(0);
    Ok(())
}

/// What the walk of a snapshot found: its numbers, and where its texts, values and words lie in
/// the bytes it walked.
#[derive(Clone, Debug)]
pub(crate) struct SnapshotParts {
    pub(crate) execution_revision: u32,
    /// The frame period declared for the program, `None` for none.
    pub(crate) frame_period: Option<FramePeriod>,
    pub(crate) identity: ProgramIdentity,
    /// The architecture and the operating system of a target-bound snapshot.
    pub(crate) placement: Option<(Range<usize>, Range<usize>)>,
    pub(crate) model_id: Range<usize>,
    pub(crate) state_t: f64,
    pub(crate) prev_t: Option<f64>,
    pub(crate) value_count: usize,
    pub(crate) values: Range<usize>,
    pub(crate) words: Range<usize>,
    pub(crate) skipped: f64,
}

impl SnapshotParts {
    /// The connector values in `bytes`, the ones that were walked.
    pub(crate) fn values<'a>(&self, bytes: &'a [u8]) -> SnapshotValues<'a> {
        SnapshotValues(Reader::borrowing(
            &bytes[self.values.clone()],
            self.values.start as u64,
        ))
    }

    pub(crate) fn word_count(&self) -> usize {
        self.words.len() / 8
    }

    /// The state words in `bytes`, the ones that were walked.
    pub(crate) fn words<'a>(&self, bytes: &'a [u8]) -> impl ExactSizeIterator<Item = u64> + 'a {
        bytes[self.words.clone()]
            .chunks_exact(8)
            .map(|word| u64::from_le_bytes(word.try_into().expect("eight bytes")))
    }
}

/// A connector value as a snapshot spells it. An enumeration's class is in the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SnapshotValue {
    Real(u64),
    Integer(i64),
    Boolean(bool),
    Enum(u32),
}

impl SnapshotValue {
    /// The value for a connector of type `target`, or `None` when that is another type. An ordinal
    /// is not compared with the members of its class here.
    pub(crate) fn of_type(self, target: ValueType) -> Option<Value> {
        match (self, target) {
            (Self::Real(bits), ValueType::Real) => Some(Value::Real(f64::from_bits(bits))),
            (Self::Integer(value), ValueType::Integer) => Some(Value::Integer(value)),
            (Self::Boolean(value), ValueType::Boolean) => Some(Value::Boolean(value)),
            (Self::Enum(ordinal), ValueType::Enum(class)) => Some(Value::Enum { class, ordinal }),
            _ => None,
        }
    }

    /// The name of the value's type, for a refusal.
    pub(crate) fn type_name(self) -> &'static str {
        match self {
            Self::Real(_) => "Real",
            Self::Integer(_) => "Integer",
            Self::Boolean(_) => "Boolean",
            Self::Enum(_) => "Enum",
        }
    }
}

/// The connector values of a snapshot, read one at a time.
pub(crate) struct SnapshotValues<'a>(Reader<'a, NoAllocation>);

impl SnapshotValues<'_> {
    /// The next value.
    ///
    /// # Errors
    /// [`EngineStateError::MalformedSnapshot`] at the end, and for what no value spells. Neither
    /// is left in bytes that were walked, for as many values as they count.
    pub(crate) fn read(&mut self) -> Result<SnapshotValue, EngineStateError> {
        let reader = &mut self.0;
        let tag_offset = reader.offset();
        let tag = reader.u8()?;
        let payload_offset = reader.offset();
        Ok(match tag {
            REAL => SnapshotValue::Real(reader.u64()?),
            INTEGER => SnapshotValue::Integer(reader.i64()?),
            BOOLEAN => SnapshotValue::Boolean(match reader.u8()? {
                0 => false,
                1 => true,
                value => {
                    return malformed(payload_offset, format!("invalid Boolean value {value}"));
                }
            }),
            ENUM => match reader.u32()? {
                0 => return malformed(payload_offset, "connector enum ordinal is zero"),
                ordinal => SnapshotValue::Enum(ordinal),
            },
            tag => return malformed(tag_offset, format!("invalid value tag {tag}")),
        })
    }
}

/// Walk `bytes` from end to end and say where everything is. The refusals come in the order of the
/// bytes, after those of the frame.
///
/// # Errors
/// As [`crate::state_framing::open`], then [`EngineStateError::MalformedSnapshot`] at the first
/// body field that breaks its bound.
pub(crate) fn read_snapshot(bytes: &[u8]) -> Result<SnapshotParts, EngineStateError> {
    let framed = crate::state_framing::open(bytes, &STATE_SNAPSHOT)?;
    let mut reader = Reader::borrowing(framed.body, HEADER_BYTES as u64);

    let offset = reader.offset();
    let frame_period = match reader.u64()? {
        0 => None,
        bits => match FramePeriod::from_seconds(f64::from_bits(bits)) {
            Ok(period) => Some(period),
            Err(error) => return malformed(offset, error.to_string()),
        },
    };
    let digest = reader.slice(ProgramIdentity::BYTES)?;
    let identity = ProgramIdentity::from_digest(digest.try_into().expect("fixed-size slice"));

    let offset = reader.offset();
    let placement = match reader.u8()? {
        0 => None,
        1 => Some((
            text_range(&mut reader, PLACEMENT_TEXT_BYTES, "placement architecture")?,
            text_range(
                &mut reader,
                PLACEMENT_TEXT_BYTES,
                "placement operating system",
            )?,
        )),
        tag => return malformed(offset, format!("invalid placement tag {tag}")),
    };
    let model_id = text_range(&mut reader, 0..=MODEL_ID_BYTES, "model id")?;

    let offset = reader.offset();
    let state_t = f64::from_bits(reader.u64()?);
    if !state_t.is_finite() {
        return malformed(offset, "model time is not finite");
    }
    let offset = reader.offset();
    let flag = reader.u8()?;
    let bits_offset = reader.offset();
    let bits = reader.u64()?;
    let prev_t = match flag {
        0 if bits == 0 => None,
        0 => return malformed(bits_offset, "an absent previous tick time is not zero"),
        1 if bits == state_t.to_bits() => Some(state_t),
        1 => {
            return malformed(
                bits_offset,
                "previous tick time must be finite and bit-equal to model time",
            );
        }
        flag => return malformed(offset, format!("invalid previous-time flag {flag}")),
    };

    let count = reader.u32()?;
    let value_count = reader.bounded_count(
        u64::from(count),
        SHORTEST_VALUE_BYTES,
        "connector value count",
    )?;
    let start = position(&reader);
    let mut values = SnapshotValues(reader);
    for _ in 0..value_count {
        values.read()?;
    }
    let SnapshotValues(mut reader) = values;
    let values = start..position(&reader);

    // Everything behind the count is known, so the count is right or it is refused here, before
    // one word is read.
    let offset = reader.offset();
    let count = reader.u64()?;
    let rest = count
        .checked_mul(8)
        .and_then(|words| words.checked_add(TAIL_BYTES))
        .and_then(|rest| usize::try_from(rest).ok());
    if rest != Some(reader.remaining()) {
        return malformed(
            offset,
            format!("state word count {count} does not fill the rest of the body"),
        );
    }
    let start = position(&reader);
    reader.slice(reader.remaining() - TAIL_BYTES as usize)?;
    let words = start..position(&reader);

    let offset = reader.offset();
    let skipped = f64::from_bits(reader.u64()?);
    if !skipped.is_finite() {
        return malformed(offset, "skipped total is not finite");
    }
    let offset = reader.offset();
    let flags = reader.u32()?;
    if flags != 0 {
        return malformed(offset, format!("reserved flags are nonzero: {flags:#x}"));
    }
    debug_assert!(reader.is_empty(), "the word count accounts for every byte");
    Ok(SnapshotParts {
        execution_revision: framed.execution_revision,
        frame_period,
        identity,
        placement,
        model_id,
        state_t,
        prev_t,
        value_count,
        values,
        words,
        skipped,
    })
}

/// Read one text and say where it lies.
fn text_range(
    reader: &mut Reader<'_, NoAllocation>,
    bounds: RangeInclusive<usize>,
    what: &str,
) -> Result<Range<usize>, EngineStateError> {
    let length = reader.text(bounds, what)?.len();
    let end = position(reader);
    Ok(end - length..end)
}

/// Where `reader` is, counted from the start of the snapshot. A snapshot is at most 64 MiB, so an
/// offset in one is always an index.
fn position(reader: &Reader<'_, NoAllocation>) -> usize {
    reader.offset() as usize
}

fn malformed<T>(offset: u64, detail: impl Into<String>) -> Result<T, EngineStateError> {
    Err(EngineStateError::MalformedSnapshot {
        offset,
        detail: detail.into(),
    })
}
