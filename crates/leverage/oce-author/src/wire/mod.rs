//! The strict-JSON wire form (authoring note, "Wire form"; decisions 8 and 11).
//!
//! [`from_wire_str`] reads a document into the model and [`to_wire_string`] writes the model
//! canonically. Reading is bounded before anything is allocated per element: the document size
//! ([`MAX_WIRE_BYTES`]), nesting depth ([`MAX_WIRE_DEPTH`]), list lengths ([`MAX_WIRE_LIST_LEN`])
//! and string lengths ([`MAX_WIRE_STRING_BYTES`]) are each checked, and every refusal is a typed
//! [`WireError`], never a panic. Names are carried unchecked so that [`crate::validate()`] reports a
//! bad name as a finding.
//!
//! Every object is closed in shape as well as in keys (GitHub #544): an object is read only from a
//! JSON object, never from a list of its values or from any other type, a signal type only from a
//! string, and `null` is never a value (an absent value is `""`, `[]` or `false`). Each such
//! refusal carries a path. Optional `io` objects use [`WireError::Io`] and the shared codec.
//!
//! The canonical spelling is fixed: the key order of the schema, two-space indentation, one
//! entry per line (compact `io` objects), one trailing newline, ASCII-only strings, integers without a fraction and reals
//! in the shortest round-trip spelling. For every document `d` this module writes,
//! `to_wire_string(&from_wire_str(d)?)? == d`.

mod closed;
mod codes;
mod dto;
mod scan;

use std::fmt;

use crate::json::Json;
pub use crate::location::Location;
use crate::model::{Bound, Boundary, Literal, ParamValue, Sequence};
use crate::validate::Anchor;

pub use codes::WIRE_CODES;
pub(crate) use dto::{WireSequence, split_connection};

/// The largest wire document, in bytes (4 MiB, the text form's bound).
pub const MAX_WIRE_BYTES: usize = 4 * 1024 * 1024;

/// The deepest nesting of objects and arrays. The deepest well-formed document nests six levels
/// (sequence, blocks, block, params, assignment, value object); two more are allowed so that a
/// misplaced value is reported as a wrong type, not as depth.
pub const MAX_WIRE_DEPTH: usize = 8;

/// The longest list (parameters, boundaries, blocks, assignments, connections or port overrides).
pub const MAX_WIRE_LIST_LEN: usize = 65_536;

/// The longest string token, in bytes as written (escapes counted as written).
pub const MAX_WIRE_STRING_BYTES: usize = 4_096;

/// Why a wire document was refused. Never a panic.
///
/// [`WireError::code`] is the stable kebab-case name of the refusal, one of [`WIRE_CODES`], and
/// [`WireError::location`] its line and column where it has one. Branch on the code: the enum is
/// `#[non_exhaustive]`, so a match on its variants outside this crate cannot be complete.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    /// The bytes are not UTF-8; carries the offset of the first bad byte.
    #[non_exhaustive]
    NotUtf8 {
        /// Byte offset.
        offset: usize,
    },
    /// The document starts with a byte-order mark.
    ByteOrderMark,
    /// The document is larger than [`MAX_WIRE_BYTES`].
    #[non_exhaustive]
    TooLarge {
        /// The document size in bytes.
        bytes: usize,
        /// The limit.
        limit: usize,
    },
    /// Objects and arrays nest deeper than [`MAX_WIRE_DEPTH`].
    #[non_exhaustive]
    TooDeep {
        /// Where the refused level opens.
        at: Location,
        /// The limit.
        limit: usize,
    },
    /// A list is longer than [`MAX_WIRE_LIST_LEN`].
    #[non_exhaustive]
    ListTooLong {
        /// Where the list opens.
        at: Location,
        /// The limit.
        limit: usize,
    },
    /// A string is longer than [`MAX_WIRE_STRING_BYTES`].
    #[non_exhaustive]
    StringTooLong {
        /// Where the source string opens; absent when writing a model.
        at: Option<Location>,
        /// The limit.
        limit: usize,
    },
    /// An object repeats a key.
    #[non_exhaustive]
    DuplicateKey {
        /// A bounded, escaped excerpt of the repeated key.
        key: String,
        /// Where the repeat is.
        at: Location,
    },
    /// `NaN` or `Infinity` spelled as a number, or a real that overflows binary64.
    #[non_exhaustive]
    NonFiniteNumber {
        /// Where the number is.
        at: Location,
    },
    /// An integer token (no fraction or exponent) outside the `i64` range.
    #[non_exhaustive]
    IntegerOutOfRange {
        /// Where the number is.
        at: Location,
    },
    /// A string carries a control character, raw or escaped: anything in C0, DEL or C1. The one
    /// exception is a line feed written as the escape `\n`; a raw line feed inside a string is
    /// refused like the rest. `\u000A` is the equivalent Unicode escape.
    #[non_exhaustive]
    ControlCharacter {
        /// Where it is.
        at: Location,
    },
    /// An object carries a key its schema does not define.
    #[non_exhaustive]
    UnknownKey {
        /// A bounded, escaped excerpt of the key.
        key: String,
        /// Where the parse stopped.
        at: Location,
    },
    /// An object lacks a required key.
    #[non_exhaustive]
    MissingKey {
        /// The key.
        key: String,
        /// Where the parse stopped.
        at: Location,
    },
    /// A value has the wrong JSON type or an unknown enumerator: a list, a string, a number, a
    /// boolean or `null` where an object belongs, an object or a list where a scalar belongs, or a
    /// scalar or an object where a list belongs.
    #[non_exhaustive]
    WrongType {
        /// A bounded, escaped excerpt of what the parser found and expected.
        detail: String,
        /// A bounded, escaped path from the root: keys joined by dots and list indexes
        /// in brackets, counted from zero (`inputs[0].originSubject`, `blocks[1].params[0].value`), or
        /// `document` for the root itself.
        path: String,
        /// Where the parse stopped.
        at: Location,
    },
    /// The document is not JSON.
    #[non_exhaustive]
    Syntax {
        /// A bounded, escaped excerpt of what the parser found.
        detail: String,
        /// Where the parse stopped.
        at: Location,
    },
    /// A boundary's `min` or `max` list has a second item; a bound list holds at most one number
    /// (issue #492).
    #[non_exhaustive]
    BoundListTooLong {
        /// Where the parse stopped.
        at: Location,
    },
    /// A connection string does not have exactly one `->`.
    #[non_exhaustive]
    MalformedConnection {
        /// The connection's index in `connections`.
        index: usize,
        /// The string as written.
        text: String,
    },
    /// A boundary record failed the shared codec.
    #[non_exhaustive]
    Record {
        /// Shared codec coordinates.
        fault: crate::RecordFault,
        /// Indexed wire field, including the boundary and record positions.
        path: String,
        /// Opening quote of the source value, absent when writing a model.
        at: Option<Location>,
    },
    /// Engineering settings failed the shared codec.
    #[non_exhaustive]
    Io {
        /// Bounded subject, category and field.
        fault: crate::IoFault,
        /// Indexed wire path of the settings object.
        path: String,
        /// Start of the value when reading.
        at: Option<Location>,
    },
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { fault, path, at } => {
                write!(f, "{fault} at {path}")?;
                if let Some(at) = at {
                    write!(f, ", {at}")?;
                }
                Ok(())
            }
            Self::Record { fault, path, at } => {
                write!(f, "{fault} at {path}")?;
                if let Some(at) = at {
                    write!(f, ", {at}")?;
                }
                Ok(())
            }
            Self::NotUtf8 { offset } => write!(f, "byte {offset} is not UTF-8"),
            Self::ByteOrderMark => f.write_str("the document starts with a byte-order mark"),
            Self::TooLarge { bytes, limit } => {
                write!(
                    f,
                    "the document is {bytes} bytes; at most {limit} are allowed"
                )
            }
            Self::TooDeep { at, limit } => {
                write!(f, "nesting deeper than {limit} levels at {at}")
            }
            Self::ListTooLong { at, limit } => {
                write!(f, "the list at {at} has more than {limit} entries")
            }
            Self::StringTooLong {
                at: Some(at),
                limit,
            } => {
                write!(f, "the string at {at} is longer than {limit} bytes")
            }
            Self::StringTooLong { at: None, limit } => {
                write!(f, "a canonical wire string is longer than {limit} bytes")
            }
            Self::DuplicateKey { key, at } => write!(f, "duplicate key `{key}` at {at}"),
            Self::NonFiniteNumber { at } => write!(f, "a non-finite number at {at}"),
            Self::IntegerOutOfRange { at } => {
                write!(f, "an integer outside the 64-bit signed range at {at}")
            }
            Self::ControlCharacter { at } => {
                write!(f, "a control character in a string at {at}")
            }
            Self::UnknownKey { key, at } => write!(f, "unknown key `{key}` at {at}"),
            Self::MissingKey { key, at } => write!(f, "missing key `{key}` at {at}"),
            Self::WrongType { detail, path, at } => write!(f, "{detail} at {path}, {at}"),
            Self::Syntax { detail, at } => write!(f, "not JSON: {detail} at {at}"),
            Self::BoundListTooLong { at } => {
                write!(
                    f,
                    "a bound list holds at most one number; a second item at {at}"
                )
            }
            Self::MalformedConnection { index, text } => write!(
                f,
                "connection {index} `{text}` is not `source -> target` with exactly one `->`"
            ),
        }
    }
}

impl std::error::Error for WireError {}

/// Read wire bytes: [`from_wire_str`] after a UTF-8 check.
///
/// # Errors
///
/// [`WireError::NotUtf8`], or any refusal of [`from_wire_str`].
pub fn from_wire_bytes(bytes: &[u8]) -> Result<Sequence, WireError> {
    if bytes.len() > MAX_WIRE_BYTES {
        return Err(WireError::TooLarge {
            bytes: bytes.len(),
            limit: MAX_WIRE_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|error| WireError::NotUtf8 {
        offset: error.valid_up_to(),
    })?;
    from_wire_str(text)
}

/// Read a wire document into the model.
///
/// Numbers: a token with no fraction or exponent is an `Integer` (`-0` reads as `Integer(0)`); any
/// other token is a `Real` read with correct rounding, so `-0.0` keeps its sign, `1e-400`
/// underflows to `0.0` and `1e999` is refused as non-finite. An Integer assigned to a Real
/// parameter widens within ±2^53; stage 1 refuses larger magnitudes, even if exact.
///
/// # Errors
///
/// A typed [`WireError`] for a document over a bound, with a byte-order mark, a duplicate key, a
/// non-finite or out-of-range number, a control character, an unknown or missing key, a wrong
/// type (an object spelled as a list of its values among them, and `null` anywhere), broken
/// syntax, a bound list with a second item, or a connection without exactly one `->`. Never
/// panics.
pub fn from_wire_str(text: &str) -> Result<Sequence, WireError> {
    if text.len() > MAX_WIRE_BYTES {
        return Err(WireError::TooLarge {
            bytes: text.len(),
            limit: MAX_WIRE_BYTES,
        });
    }
    if text.starts_with('\u{feff}') {
        return Err(WireError::ByteOrderMark);
    }
    let scan = scan::scan(text)?;
    let track = closed::Track::default();
    let dto = if scan.negative_zeros.is_empty() {
        read_closed(text, &track)
    } else {
        // Blank the sign of each integer `-0` token (same length, so positions hold).
        let mut bytes = text.as_bytes().to_vec();
        for &at in &scan.negative_zeros {
            bytes[at] = b' ';
        }
        let unsigned = String::from_utf8(bytes).map_err(|error| WireError::NotUtf8 {
            offset: error.utf8_error().valid_up_to(),
        })?;
        read_closed(&unsigned, &track)
    }
    .map_err(|error| classify(&error, &track))?;
    let mut model = dto.into_model(&scan)?;
    scan.apply_io(text, &mut model)?;
    checked_wire(&model, Some(&scan))?;
    Ok(model)
}

/// The typed parse through the closed-shape adapter, refusing anything after the root value.
fn read_closed(text: &str, track: &closed::Track) -> Result<WireSequence, serde_json::Error> {
    use serde::Deserialize as _;
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let dto = WireSequence::deserialize(closed::Closed::new(&mut deserializer, track))?;
    deserializer.end()?;
    Ok(dto)
}

/// Map a `serde_json` refusal onto the typed vocabulary. serde's data-error messages are stable
/// (`unknown field`, `missing field`, `duplicate field`); anything else is a wrong type at the
/// path `track` kept, and a syntax or end-of-input error is [`WireError::Syntax`].
fn classify(error: &serde_json::Error, track: &closed::Track) -> WireError {
    let at = Location::new(error.line(), error.column());
    let full = error.to_string();
    let suffix = format!(" at line {} column {}", at.line, at.column);
    let detail = full.strip_suffix(&suffix).unwrap_or(&full);
    let quoted = |prefix: &str| -> Option<String> {
        let rest = detail.strip_prefix(prefix)?;
        let end = rest.find('`')?;
        Some(oce_api::quoted_identifier(&rest[..end]))
    };
    match error.classify() {
        serde_json::error::Category::Data => {
            if let Some(key) = quoted("unknown field `") {
                WireError::UnknownKey { key, at }
            } else if let Some(key) = quoted("missing field `") {
                WireError::MissingKey { key, at }
            } else if let Some(key) = quoted("duplicate field `") {
                WireError::DuplicateKey { key, at }
            } else if detail.starts_with(dto::BOUND_LIST_TOO_LONG) {
                WireError::BoundListTooLong { at }
            } else {
                WireError::WrongType {
                    detail: oce_api::quoted_identifier(detail),
                    path: oce_api::quoted_identifier(&track.failed_path()),
                    at,
                }
            }
        }
        _ => WireError::Syntax {
            detail: oce_api::quoted_identifier(detail),
            at,
        },
    }
}

fn boundary_path(anchor: Anchor) -> String {
    match anchor {
        Anchor::Input(i) => format!("inputs[{i}]"),
        Anchor::Output(i) => format!("outputs[{i}]"),
        _ => "originRoot".into(),
    }
}

fn invalid(source: Option<&scan::Scan>, anchor: Anchor, field: &str, detail: String) -> WireError {
    let owner = boundary_path(anchor);
    let path = match field {
        "originRoot" => owner,
        "name" => format!("{owner}.name"),
        _ => format!("{owner}.originSubject.{field}"),
    };
    WireError::WrongType {
        path,
        detail,
        at: source
            .and_then(|s| s.location(anchor, 0, field))
            .unwrap_or_else(|| Location::new(1, 1)),
    }
}

/// Write canonical ASCII wire, omitting comments and unit suffixes.
/// # Errors
/// Refuses invalid evidence and output above any wire spelling limit before returning bytes.
pub fn to_wire_string(sequence: &Sequence) -> Result<String, WireError> {
    checked_wire(sequence, None)
}

fn checked_wire(sequence: &Sequence, source: Option<&scan::Scan>) -> Result<String, WireError> {
    sequence
        .check_evidence()
        .map_err(|(anchor, _, detail)| match detail {
            crate::EvidenceError::Io { source: fault } => WireError::Io {
                fault,
                path: scan::io_path(anchor),
                at: source.and_then(|s| s.location(anchor, 0, "io")),
            },
            crate::EvidenceError::Record { source: fault } => {
                let mut path = format!("{}.records[{}]", boundary_path(anchor), fault.ordinal);
                let field = match fault.field {
                    "language" | "version" | "format" | "payload" => fault.field,
                    "records" if fault.kind == oce_api::semantic::Fault::Limit => "",
                    _ => "payload",
                };
                if !field.is_empty() {
                    path.push('.');
                    path.push_str(field);
                }
                let at = source.and_then(|s| s.location(anchor, fault.ordinal, field));
                WireError::Record { fault, path, at }
            }
            crate::EvidenceError::Invalid { problem: reason } => {
                let field = match anchor {
                    Anchor::Input(i) => origin_field(&sequence.inputs[i], crate::Dir::In),
                    Anchor::Output(i) => origin_field(&sequence.outputs[i], crate::Dir::Out),
                    _ => "originRoot",
                };
                invalid(source, anchor, field, reason)
            }
        })?;
    let source_error = |error| match error {
        WireError::Io { fault, path, .. } => WireError::Io {
            at: source.and_then(|s| s.io_location(&path)),
            fault,
            path,
        },
        WireError::StringTooLong { limit, .. } => WireError::StringTooLong {
            at: source.and_then(|scan| scan.expanded_string),
            limit,
        },
        other => other,
    };
    let output = canonical(sequence).map_err(source_error)?;
    if output.len() > MAX_WIRE_BYTES {
        return Err(WireError::TooLarge {
            bytes: output.len(),
            limit: MAX_WIRE_BYTES,
        });
    }
    scan::scan(&output).map_err(source_error)?;
    Ok(output)
}

fn origin_field(boundary: &Boundary, expected: crate::Dir) -> &'static str {
    match &boundary.origin_subject {
        Some(origin) if origin.direction != expected => "direction",
        Some(_) => "iri",
        None => "name",
    }
}

fn canonical(sequence: &Sequence) -> Result<String, WireError> {
    let params = sequence
        .params
        .iter()
        .map(|p| {
            Json::obj([
                ("name", Json::str(p.name.as_str())),
                ("type", Json::str(p.value_type.as_str())),
                ("value", literal(&p.value)),
            ])
        })
        .collect();
    let blocks = sequence
        .blocks
        .iter()
        .map(|b| {
            let assignments = b
                .assignments
                .iter()
                .map(|a| {
                    let value = match &a.value {
                        ParamValue::Literal(lit) => literal(lit),
                        ParamValue::Ref(name) => Json::obj([("ref", Json::str(name.as_str()))]),
                    };
                    Json::obj([("name", Json::str(a.name.as_str())), ("value", value)])
                })
                .collect();
            Json::obj([
                ("name", Json::str(b.name.as_str())),
                ("class", Json::str(&b.class_path)),
                ("guard", text(b.guard.as_ref())),
                (
                    "ports",
                    Json::Arr(
                        b.ports
                            .iter()
                            .map(|p| {
                                Json::obj([
                                    ("name", Json::str(p.name.as_str())),
                                    ("min", bound(p.min)),
                                    ("max", bound(p.max)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("params", Json::Arr(assignments)),
            ])
        })
        .collect();
    let connections = sequence
        .connections
        .iter()
        .map(|c| Json::Str(c.spelling()))
        .collect();
    let mut budget = oce_api::engineering::IoBudget::default();
    let root_error = |fault| WireError::Io {
        fault,
        path: "io".into(),
        at: None,
    };
    let root = if let Some(raw) = sequence
        .root_json(&mut Default::default())
        .map_err(root_error)?
    {
        // Preserve the codec's key order and compact spelling, with the wire's ASCII escapes.
        let mut ascii = String::new();
        for unit in raw.encode_utf16() {
            if unit < 127 {
                ascii.push(char::from(unit as u8));
            } else {
                ascii.push_str(&format!("\\u{unit:04x}"));
            }
        }
        // The wire reader charges this exact spelling, including the ASCII escapes.
        budget
            .decode_root(&ascii)
            .map_err(|e| root_error(crate::IoFault::new(&sequence.io_subject(None), e)))?;
        Some(ascii)
    } else {
        None
    };
    let mut document = Json::obj([
        ("sequence", Json::str(sequence.name.as_str())),
        ("root_prefix", Json::str(&sequence.root_prefix)),
        ("originRoot", text(sequence.origin_root.as_ref())),
        (
            "derived_from",
            Json::str(sequence.derived_from.as_ref().map_or("", |id| id.as_str())),
        ),
        ("params", Json::Arr(params)),
        ("inputs", boundaries(sequence, crate::Dir::In, &mut budget)?),
        (
            "outputs",
            boundaries(sequence, crate::Dir::Out, &mut budget)?,
        ),
        ("blocks", Json::Arr(blocks)),
        ("connections", Json::Arr(connections)),
    ]);
    if let (Json::Obj(fields), Some(ascii)) = (&mut document, root) {
        fields.insert(3, ("io".into(), Json::Raw(ascii)));
    }
    Ok(document.to_document())
}

fn literal(value: &Literal) -> Json {
    match value {
        Literal::Integer(v) => Json::integer(*v),
        Literal::Real(v) => Json::real(*v),
        Literal::Boolean(v) => Json::boolean(*v),
        Literal::Text(v) => Json::str(v),
        Literal::Member(m) => Json::obj([("member", Json::Str(m.spelling()))]),
    }
}

fn bound(value: Option<Bound>) -> Json {
    Json::Arr(
        value
            .map(|b| match b {
                Bound::Integer(v) => Json::integer(v),
                Bound::Real(v) => Json::real(v),
            })
            .into_iter()
            .collect(),
    )
}

fn text(value: Option<&String>) -> Json {
    Json::str(value.map_or("", String::as_str))
}

fn boundaries(
    sequence: &Sequence,
    dir: crate::Dir,
    budget: &mut oce_api::engineering::IoBudget,
) -> Result<Json, WireError> {
    let (list, key) = match dir {
        crate::Dir::In => (&sequence.inputs, "inputs"),
        crate::Dir::Out => (&sequence.outputs, "outputs"),
    };
    list.iter()
        .enumerate()
        .map(|(i, b)| {
            let origin = b.origin_subject.as_ref();
            let mut node = Json::obj([
                ("name", Json::str(b.name.as_str())),
                ("type", Json::str(b.value_type.as_str())),
                ("guard", text(b.guard.as_ref())),
                ("quantity", text(b.quantity.as_ref())),
                ("display_unit", text(b.display_unit.as_ref())),
                ("min", bound(b.min)),
                ("max", bound(b.max)),
                ("unit", text(b.unit.as_ref())),
                (
                    "originSubject",
                    Json::obj([
                        (
                            "direction",
                            Json::str(origin.map_or("", crate::OriginSubject::side)),
                        ),
                        ("iri", text(origin.map(|o| &o.iri))),
                    ]),
                ),
                (
                    "records",
                    Json::Arr(
                        b.records
                            .iter()
                            .map(|r| {
                                Json::obj([
                                    ("language", Json::str(&r.language)),
                                    ("version", Json::str(&r.version)),
                                    ("format", Json::str(&r.format)),
                                    ("payload", Json::str(&r.payload)),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ]);
            if let Some(raw) = b.io_json(dir, budget).map_err(|e| WireError::Io {
                fault: crate::IoFault::new(&sequence.io_subject(Some(b.name.as_str())), e),
                path: format!("{key}[{i}].io"),
                at: None,
            })? && let Json::Obj(entries) = &mut node
            {
                entries.push(("io".into(), Json::Raw(raw)));
            }
            Ok(node)
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Json::Arr)
}
