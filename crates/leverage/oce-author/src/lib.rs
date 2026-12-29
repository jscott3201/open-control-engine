#![forbid(unsafe_code)]
//! `oce-author`: the authoring layer's library (authoring note `docs/design/authoring-layer.md`,
//! GitHub issue #463).
//!
//! A person or an agent writes a control sequence without touching JSON-LD. This crate holds:
//!
//! - the typed **model** ([`Sequence`] and its parts) — one flat, single-root sequence of
//!   parameters, boundary connectors, leaf blocks and connections, in authored order;
//! - a typed **builder** ([`SequenceBuilder`]) that refuses what it can see without the catalog;
//! - the strict-JSON **wire form** ([`from_wire_str`], [`to_wire_string`]) with closed objects,
//!   bounded reads, one canonical spelling and a typed [`WireError`] with a stable code
//!   ([`WireError::code`], [`WIRE_CODES`]), and its JSON **schema** ([`wire_schema`],
//!   [`WIRE_SCHEMA`]) derived from the wire DTOs and pinned byte for byte;
//! - the two-stage **validator** ([`validate()`], [`Finding`]): stage 1 judges the model against
//!   the catalog `oce-api` publishes ([`validate_author_side`]); stage 2 emits, loads the bytes in
//!   a throwaway engine and maps every engine diagnostic back onto the model; [`emit_validated`]
//!   runs both over the document it emits under the caller's options, so stage 2 loads exactly
//!   the bytes returned;
//! - the **emitter** ([`emit()`], [`EmitOptions`]): one deterministic, canonical path from the model
//!   to flat CXF, in authored order, refusing any model stage 1 refuses;
//! - the **importer** ([`import_cxf`], [`import_graph_v0`]): the in-subset library CXF and the
//!   frozen prototype's v0 graph JSON into the model, refusing everything else with a typed
//!   [`ImportError`] ([`ImportErrorKind::code`]) and reporting what it read and did not carry
//!   ([`ImportReport`]);
//! - the **text form** ([`parse_text`], [`print_text`], [`fmt_text`]): a terse line grammar with a
//!   hand-written recursive-descent parser, bounded at parse with one typed [`ParseError`] per
//!   malformed construct, a canonical printer and an idempotent `fmt`; [`validate_text`] places
//!   every finding on the text ([`SourceMap`]) and returns them in a [`ValidateTextReport`].
//!
//! The `oce` CLI is a later item of the M2 milestone. The crate sits above the
//! facade: it depends on `oce-api` only, never evaluates an expression, and loads only throwaway
//! engines of its own (stage 2), never one a host runs.

mod builder;
mod counted;
mod emit;
mod engineering;
#[cfg(test)]
mod error_texts_tests;
mod guard;
mod identifier;
mod import;
mod json;
mod location;
mod model;
mod provenance;
mod schema;
mod text;
mod validate;
mod wire;

pub use builder::{BuildError, SequenceBuilder};
pub use emit::{
    CLASS_BASE, DEFAULT_NAMESPACE, EmitError, EmitOptions, MAX_NAMESPACE_BYTES,
    TRANSLATION_SOFTWARE_VERSION, emit,
};
pub use engineering::{IO_SETTINGS, IoFault};
pub use identifier::{
    Identifier, IdentifierError, MAX_IDENTIFIER_BYTES, MAX_PROVENANCE_ID_BYTES,
    MODELICA_RESERVED_WORDS, NON_FINITE_WORDS, ProvenanceId, ProvenanceIdError, TEXT_FORM_KEYWORDS,
    check_declared_name, check_identifier_syntax, check_provenance_id,
};
pub use import::{
    Dropped, DroppedProperty, IMPORT_ERROR_CODES, ImportError, ImportErrorKind, ImportOptions,
    ImportReport, Imported, Limit, MAX_V0_COMMENT_LINE_BYTES, Normalised, SourceForm, StrictJson,
    Truncated, V0_PROVENANCE_COMMENT, import_cxf, import_graph_v0,
};
pub use location::Location;
pub use model::{
    Annotations, Assignment, Block, Bound, Boundary, Connection, Dir, Endpoint, Literal, MemberRef,
    OriginSubject, ParamValue, ParameterType, PortBounds, SemanticRecord, Sequence,
    SequenceParameter, SignalType,
};
pub use oce_api::engineering::{
    Fault as IoFaultKind, Physical, PortSettings, RootSettings, TrendCadence, TrendRequest,
};
pub use provenance::{EvidenceError, RecordFault};
pub use schema::{
    SCHEMA_PROFILE_KEYWORDS, WIRE_SCHEMA, authorable_class_paths, parameter_type_names, wire_schema,
};
pub use text::{
    BAD_ESCAPE, BASE_UNIT_SYMBOLS, BYTE_ORDER_MARK, COMMENT_BEFORE_CLOSE, COMMENT_TOO_LONG,
    CONTROL_CHARACTER, DUPLICATE_TAG, INPUT_TOO_LARGE, INTEGER_OUT_OF_RANGE, LINE_TOO_LONG,
    MALFORMED_ATOM, MALFORMED_LIST, MALFORMED_NUMBER, MALFORMED_SUFFIX, MAX_COMMENT_BYTES,
    MAX_LINE_BYTES, MAX_LIST_DEPTH, MAX_ONE_LINE_COLUMNS, MAX_STATEMENTS_PER_KIND,
    MAX_STRING_BYTES, MAX_TEXT_BYTES, MAX_TEXT_LINES, MAX_TOKEN_BYTES, MISPLACED_STATEMENT,
    MISPLACED_VALUE, MISSING_DERIVED_FROM, MISSING_SEQUENCE, NESTING_TOO_DEEP, NON_FINITE_NUMBER,
    NOT_UTF8, PARSE_CODES, ParseError, PrintError, SEMANTIC_RECORD, STRAY_TOKEN, STRING_TOO_LONG,
    SourceMap, TOKEN_TOO_LONG, TOO_MANY_LINES, TOO_MANY_STATEMENTS, UNCLOSED_BRACKET,
    UNIT_NOT_BASE, UNKNOWN_KEYWORD, UNKNOWN_TAG, UNKNOWN_TYPE, UNTERMINATED_STRING,
    ValidateTextReport, fmt_text, parse_text, parse_text_bytes, parse_text_with_spans, print_text,
    validate_text, validate_text_author_side,
};
pub use validate::{
    CLASS_NOT_AUTHORABLE, CLASS_NOT_FOUND, CROSSED_BOUNDS, DOCUMENT_TOO_LARGE, DUPLICATE_NAME,
    DUPLICATE_PARAMETER, EMPTY_SEQUENCE, Finding, INVALID_BOUND, INVALID_GUARD, INVALID_NAME,
    INVALID_PROVENANCE_ID, INVALID_SEMANTIC_POINT, LOAD_FAILED, MALFORMED_CONNECTION,
    MAX_EXACT_INTEGER, MAX_SEMANTIC_FIELD_BYTES, MISSING_REQUIRED_PARAMETER, NON_FINITE_BOUND,
    NON_FINITE_PARAMETER, Origin, PARAMETER_KIND_MISMATCH, PARAMETER_NOT_SETTABLE,
    PARAMETER_OUT_OF_RANGE, RESOURCE_LIMIT_EXCEEDED, SINGLE_ASSIGNMENT, STAGE_ONE_CODES, Severity,
    Stage, UNIT_SUFFIX_MISMATCH, UNKNOWN_ENUM_LITERAL, UNKNOWN_ENUM_TYPE, UNKNOWN_PARAMETER,
    UNKNOWN_PARAMETER_REFERENCE, UNKNOWN_PORT, UNKNOWN_SOURCE, UNKNOWN_TARGET, Validated,
    emit_validated, validate, validate_author_side,
};
pub use wire::{
    MAX_WIRE_BYTES, MAX_WIRE_DEPTH, MAX_WIRE_LIST_LEN, MAX_WIRE_STRING_BYTES, WIRE_CODES,
    WireError, from_wire_bytes, from_wire_str, to_wire_string,
};
