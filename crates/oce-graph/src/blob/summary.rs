//! Reading what a blob records about itself, and whether this build accepts it: [`inspect()`]
//! (issues #448 and #680).
//!
//! A comparison of two blobs (`docs/design/diff.md`, decision 15) needs the content id, the class
//! table and each instance's initial-state CRC, and must be able to read them from a blob this
//! build would not run: a class whose signature hash differs from this build's is exactly what such
//! a comparison reports. So [`inspect()`] runs the decoder's own framing and structural pass
//! ([`decode()`](super::decode()) steps 1 to 6) and reads the records with the decoder's record
//! parsers: the summary's lists are the blob as written, compared with nothing.
//!
//! **A summary alone is not acceptance; its [`decode_refusal`](Summary::decode_refusal) is the
//! verdict.** Between the checks and the lists, [`inspect()`] runs the decoder's own building
//! pass (steps 7 to 10, the function [`decode()`](super::decode()) itself calls) over the same
//! framed bytes, keeps its refusal and drops what it built. `None` there is acceptance by this
//! build; `Some` is the error [`decode()`](super::decode()) returns for the same bytes. The
//! building pass constructs every block from the blob's parameters and seeds its state; it never
//! ticks. Its memory is the decoder's: bounded by the blob length, the constructed budget and
//! the state budget ([peak memory](super#peak-memory-against-blob-length)).

use alloc::vec::Vec;

use oce_blocks::{BlockKind, FramePeriod, lookup};

use super::decode::{build, index_u32};
use super::error::{BlobError, InstanceField};
use super::sections::{
    self, class_count, class_record, input_count, input_record, instance_counts, instance_record,
    output_count, output_record,
};
use super::{
    ENGINE_VERSION, EngineVersion, FORMAT_VERSION, any_class_target_bound, recorded_content_id,
};

/// What one blob records about itself: the header facts, the class table, one record per block
/// instance and the boundary I/O paths, as [`inspect()`] read them.
///
/// Every field is the blob's own statement, except [`target_bound`](Self::target_bound), which
/// is read from this build's registry, and [`decode_refusal`](Self::decode_refusal), which is
/// this build's verdict on the blob. The lists are the blob as written whatever the verdict: a
/// signature hash may differ from this build's hash for the class, and an initial-state CRC from
/// the state this build would allocate, and the verdict then says so. Paths borrow from the
/// inspected bytes.
///
/// # Invariants
/// For every value [`inspect()`] returns: `format_version` is [`FORMAT_VERSION`] and
/// `engine_version` is [`ENGINE_VERSION`] (any other is refused); `classes` is strictly
/// increasing by UTF-8 path bytes and every path is registered in this build; `instances[i].block`
/// is `i` and `instances[i].class` indexes `classes`; `inputs` is strictly increasing and `outputs`
/// non-decreasing by UTF-8 path bytes (the slot order of each list); `decode_refusal` is
/// [`decode()`](super::decode())'s error for the same bytes, `None` exactly when it returns `Ok`.
///
/// ```compile_fail,E0639
/// use oce_graph::blob::Summary;
/// fn rebuild(row: Summary<'_>) { let _ = Summary { ..row }; }
/// ```
///
/// ```
/// use oce_graph::blob::Summary;
/// fn inspect(row: Summary<'_>) { let Summary { .. } = row; }
/// ```
#[must_use = "the summary can hold the refusal of a blob that this build does not accept: read `decode_refusal`"]
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary<'a> {
    /// The format version in the header.
    pub format_version: u16,
    /// The encoder's engine version in the header.
    pub engine_version: EngineVersion,
    /// The content-id field verbatim, or `None` when it is 32 zero bytes (no content id). The
    /// bytes are never interpreted here; see [`content_id_field`](super::content_id_field).
    pub content_id: Option<[u8; 32]>,
    /// The declared frame period the blob records, or `None` when it records none. The content id
    /// does not cover it.
    pub frame_period: Option<FramePeriod>,
    /// The class table, in blob order.
    pub classes: Vec<SummaryClass<'a>>,
    /// One record per block instance, in block id order.
    pub instances: Vec<SummaryInstance>,
    /// The boundary input paths, in slot order.
    pub inputs: Vec<&'a str>,
    /// The boundary output paths, in slot order. A path may repeat here:
    /// [`decode()`](super::decode()) refuses that, the structural pass does not.
    pub outputs: Vec<&'a str>,
    /// Whether any class in the class table is target-bound in this build's registry
    /// ([`oce_blocks::class_is_target_bound`]): the outputs may depend on the platform's
    /// transcendental math library. For a blob [`decode()`](super::decode()) accepts it equals
    /// [`Decoded::target_bound`](super::Decoded::target_bound).
    pub target_bound: bool,
    /// Whether this build accepts the blob. `None`: [`decode()`](super::decode()) returns `Ok`
    /// for these bytes, so [`Executable::from_blob`](super::Executable::from_blob) builds them.
    /// `Some(error)`: this build refuses the blob, and `error` is the first refusal
    /// [`decode()`](super::decode()) reports for it, from its steps 7 to 10. It is never a
    /// refusal of steps 1 to 6, [`BlobError::UnknownClass`] or [`InstanceField::ClassIndex`]:
    /// those refuse the summary itself. It is the decoder's own result, not a second set of
    /// checks, and it holds for this build only: another engine version or registry may answer
    /// differently.
    pub decode_refusal: Option<BlobError>,
}

/// One entry of a blob's class table.
///
/// ```compile_fail,E0639
/// use oce_graph::blob::SummaryClass;
/// fn rebuild(row: SummaryClass<'_>) { let _ = SummaryClass { ..row }; }
/// ```
///
/// ```
/// use oce_graph::blob::SummaryClass;
/// fn inspect(row: SummaryClass<'_>) { let SummaryClass { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SummaryClass<'a> {
    /// The canonical class path, registered in this build.
    pub class_path: &'a str,
    /// The class signature hash the encoder recorded ([`oce_blocks::class_signature_hash`] in its
    /// build). Not compared with this build's hash for the class.
    pub signature_hash: u64,
}

/// One block instance of a blob: its class and what the blob records about its state.
///
/// ```compile_fail,E0639
/// use oce_graph::blob::SummaryInstance;
/// fn rebuild(row: SummaryInstance) { let _ = SummaryInstance { ..row }; }
/// ```
///
/// ```
/// use oce_graph::blob::SummaryInstance;
/// fn inspect(row: SummaryInstance) { let SummaryInstance { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SummaryInstance {
    /// The block id: this record's position in the instance list.
    pub block: u32,
    /// Index into [`Summary::classes`], always in range.
    pub class: u32,
    /// Whether the blob records the block as stateful (its kind tag).
    pub stateful: bool,
    /// The number of 64-bit state words the blob records for the block.
    pub state_words: u32,
    /// The CRC-32C the blob records for the block's initial state words, each word as its eight
    /// little-endian bytes. Not compared with the state this build would allocate.
    pub initial_state_crc: u32,
}

/// Read what one `OCEB` blob records about itself and whether this build accepts it, without
/// running it.
///
/// The checks are [`decode()`](super::decode())'s steps 1 to 6, by the same code and in the same
/// order (size, header and magic, format version, engine version, length, CRC-32C, profile, flags
/// and the whole structural pass), so every refusal those steps give is given here unchanged.
/// Two checks follow, because the summary's own fields depend on them:
///
/// * every class path is registered in this build ([`BlobError::UnknownClass`], the first such
///   class in table order): `target_bound` is read from this build's registry and cannot be
///   answered for a class it does not hold;
/// * every instance's class index is inside the class table ([`BlobError::InstanceMismatch`] with
///   [`InstanceField::ClassIndex`], the first such block), so the index always resolves.
///
/// Those are the only refusals. Steps 7 to 10 then run once, as the decoder's own building pass
/// over the same framed bytes, and decide nothing but
/// [`Summary::decode_refusal`]: a blob that [`decode()`](super::decode()) refuses at one of those
/// steps (a signature hash, a parameter, a connector, a connection, the schedule, the state) is
/// summarised as written with that refusal beside it. `Ok` with `decode_refusal: None` is
/// acceptance by this build; `Ok` with `Some` describes a blob this build refuses. After step 6
/// an `Err` here need not be the error [`decode()`](super::decode()) reports: this reader's two
/// checks cover the whole class table and every block before the building pass starts, so they
/// can name a class or block further on than the one the decoder stops at.
///
/// # Cost
/// Every check runs before anything is allocated, so a refusal (`Err`) allocates nothing,
/// whatever the counts in the refused bytes say. A summary then costs, in this order:
///
/// 1. the building pass, exactly what [`decode()`](super::decode()) allocates for the same bytes
///    up to its result or its refusal (the [module documentation](super#allocation) lists it), all
///    of it freed before step 2. Its peak is the decoder's
///    ([peak memory](super#peak-memory-against-blob-length)): at most 64 bytes per blob byte, and
///    on top of that the constructed budget
///    ([`MAX_CONSTRUCTED_WORDS`](crate::MAX_CONSTRUCTED_WORDS), 32 MiB) with one block under
///    construction ([`oce_blocks::MAX_CONSTRUCTION_PEAK_BYTES`], 32 MiB) and the state budget
///    ([`MAX_STATE_WORDS`](crate::MAX_STATE_WORDS), 32 MiB). So **this step is bounded by the
///    blob length and 96 MiB**, whatever the blob's parameters size: a blob whose blocks would
///    hold more is summarised with [`BlobError::ConstructedTooLarge`] or
///    [`BlobError::StateTooLarge`] as its refusal. Blocks are constructed and state is seeded;
///    nothing ticks;
/// 2. the four lists it returns, each allocated once at a count the structural pass proved
///    against the input: at most 2 bytes held per blob byte.
///
/// The two are never held together, so the peak is the larger of them and the allocation count
/// is the decoder's for the same bytes plus one per non-empty list.
///
/// # Errors
/// A typed [`BlobError`] naming the first failed check; never a panic. A refusal of the building
/// pass is not an error here: it is returned in [`Summary::decode_refusal`].
pub fn inspect(bytes: &[u8]) -> Result<Summary<'_>, BlobError> {
    let layout = sections::frame(bytes)?;
    let counts = sections::check_structure(&layout)?;

    // The two checks of this reader, in table order then block order, before any allocation.
    let mut r = layout.classes.reader();
    let class_total = class_count(&mut r)?;
    for index in 0..class_total {
        if lookup(class_record(&mut r)?.path).is_none() {
            return Err(BlobError::UnknownClass {
                class: index_u32(index),
            });
        }
    }
    let mut r = layout.instances.reader();
    let (block_total, _) = instance_counts(&mut r)?;
    for index in 0..block_total {
        let class = instance_record(&mut r)?.class;
        if !usize::try_from(class).is_ok_and(|class| class < class_total) {
            return Err(BlobError::InstanceMismatch {
                block: index_u32(index),
                field: InstanceField::ClassIndex,
            });
        }
    }

    // The verdict: the decoder's building pass over the same layout. Whatever it built is
    // dropped here, before the lists below are allocated.
    let decode_refusal = build(&layout, &counts).err();

    // Nothing below refuses: every record was parsed by the structural pass and checked above.
    let mut r = layout.classes.reader();
    class_count(&mut r)?;
    let mut classes = Vec::with_capacity(class_total);
    for _ in 0..class_total {
        let record = class_record(&mut r)?;
        classes.push(SummaryClass {
            class_path: record.path,
            signature_hash: record.hash,
        });
    }
    let target_bound = any_class_target_bound(classes.iter().map(|class| class.class_path));

    let mut r = layout.instances.reader();
    instance_counts(&mut r)?;
    let mut instances = Vec::with_capacity(block_total);
    for index in 0..block_total {
        let record = instance_record(&mut r)?;
        instances.push(SummaryInstance {
            block: index_u32(index),
            class: record.class,
            stateful: record.kind == BlockKind::Stateful,
            state_words: record.state_len,
            initial_state_crc: record.state_crc,
        });
    }

    let mut r = layout.io.reader();
    let input_total = input_count(&mut r)?;
    let mut inputs = Vec::with_capacity(input_total);
    for _ in 0..input_total {
        inputs.push(input_record(&mut r)?.path);
    }
    let output_total = output_count(&mut r)?;
    let mut outputs = Vec::with_capacity(output_total);
    for _ in 0..output_total {
        outputs.push(output_record(&mut r)?.path);
    }

    Ok(Summary {
        // `frame` refused every other format and engine version, so the header holds these two.
        format_version: FORMAT_VERSION,
        engine_version: ENGINE_VERSION,
        content_id: recorded_content_id(layout.content_id),
        frame_period: layout.frame_period,
        classes,
        instances,
        inputs,
        outputs,
        target_bound,
        decode_refusal,
    })
}
