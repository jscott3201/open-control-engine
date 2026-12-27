//! The text and the causes of each error case whose field had no name before issue #1387, as they
//! were recorded before it got one. A host logs these texts and walks the causes, so a name must
//! change neither.

use std::error::Error;

use oce_api::semantic::Fault;

use crate::{
    BuildError, EmitError, EvidenceError, Finding, IdentifierError, ImportErrorKind, IoFault,
    IoFaultKind, Limit, PrintError, ProvenanceIdError, RecordFault, SequenceBuilder, StrictJson,
    validate,
};

/// An error that a boundary record causes, and its text.
fn record() -> RecordFault {
    RecordFault {
        subject: "urn:site#plant.TSup".to_owned(),
        kind: Fault::Limit,
        ordinal: 2,
        field: "records",
    }
}
const RECORD: &str = "semantic-records Limit on urn:site#plant.TSup at record 2, field records";

/// An error that engineering settings cause, and its text.
fn io() -> IoFault {
    IoFault {
        subject: "urn:site#plant.TSup".to_owned(),
        kind: IoFaultKind::Value,
        field: "trend",
    }
}
const IO: &str = "io-value on urn:site#plant.TSup at field trend";

#[test]
fn a_named_field_leaves_the_text_and_adds_no_cause() {
    let empty = SequenceBuilder::new("demo").expect("a name").build();
    let findings: Vec<Finding> = validate(&empty);
    let cases: [(Box<dyn Error>, &str); 12] = [
        (Box::new(BuildError::Record { source: record() }), RECORD),
        (Box::new(BuildError::Io { source: io() }), IO),
        (
            Box::new(EmitError::Invalid { findings }),
            "the sequence has 1 error finding(s); first: empty-sequence at sequence: the sequence has no \
             blocks; it must contain at least one",
        ),
        (
            Box::new(IdentifierError::TooLong { bytes: 200 }),
            "the name is 200 bytes long; at most 128 are allowed",
        ),
        (
            Box::new(IdentifierError::BadCharacter { offset: 4 }),
            "byte 4 is not an ASCII letter, digit or `_` (dots are not allowed)",
        ),
        (
            Box::new(ProvenanceIdError::TooLong { bytes: 300 }),
            "the provenance id is 300 bytes long; at most 256 are allowed",
        ),
        (
            Box::new(ProvenanceIdError::BadCharacter { offset: 5 }),
            "byte 5 is not printable, non-space ASCII",
        ),
        (
            Box::new(EvidenceError::Invalid {
                problem: "stale or mismatched originSubject".to_owned(),
            }),
            "stale or mismatched originSubject",
        ),
        (Box::new(EvidenceError::Record { source: record() }), RECORD),
        (Box::new(EvidenceError::Io { source: io() }), IO),
        (Box::new(PrintError::Record { source: record() }), RECORD),
        (Box::new(PrintError::Io { source: io() }), IO),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
        assert!(error.source().is_none(), "the cause of {text:?}");
    }
}

/// These have a code, and are no `Error` of their own: they stand in an `ImportError`.
#[test]
fn a_named_field_leaves_the_text_and_the_code_of_an_import_error() {
    for (kind, code, text) in [
        (
            ImportErrorKind::NotStrictJson {
                source: StrictJson::NotUtf8 { offset: 9 },
            },
            "not-strict-json",
            "not strict JSON: byte 9 is not UTF-8",
        ),
        (
            ImportErrorKind::LimitExceeded {
                source: Limit::Depth { limit: 32 },
            },
            "limit-exceeded",
            "over a read bound: nesting deeper than 32 levels",
        ),
        (
            ImportErrorKind::Record { source: record() },
            "semantic-record",
            RECORD,
        ),
        (ImportErrorKind::Io { source: io() }, "io-settings", IO),
    ] {
        assert_eq!(kind.code(), code);
        assert_eq!(kind.to_string(), text);
    }
}
