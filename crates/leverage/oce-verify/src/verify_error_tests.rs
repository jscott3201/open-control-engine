use std::collections::BTreeSet;

use super::*;

/// The position of `kind` in the declaration. The match is exhaustive, so a new variant does not
/// compile until it has a row here, in `ALL` and in `VERIFY_ERROR_CODES`.
fn declared_index(kind: VerifyErrorKind) -> usize {
    use VerifyErrorKind as K;
    match kind {
        K::SubjectLoadFailed => 0,
        K::UnknownInput => 1,
        K::AmbiguousInput => 2,
        K::DuplicateInput => 3,
        K::InputNotSupplied => 4,
        K::UnknownOutput => 5,
        K::AmbiguousOutput => 6,
        K::ParamPathUnknown => 7,
        K::ParamPathAmbiguous => 8,
        K::ParamPathDuplicate => 9,
        K::ParamRefused => 10,
        K::ValueTypeMismatch => 11,
        K::ValueNotRepresentable => 12,
        K::EnumPortUnsupported => 13,
        K::UnsupportedPortType => 14,
        K::TooManyFrames => 15,
        K::WhenUnknown => 16,
        K::WhenAmbiguous => 17,
        K::WhenNotBoolean => 18,
        K::ToleranceOnDiscreteOutput => 19,
        K::TooManyPoints => 20,
        K::TooManyInstants => 21,
        K::TooManyLoadBytes => 22,
        K::TooManyFrameBytes => 23,
        K::MutantMissing => 24,
        K::MutantUnlisted => 25,
        K::DuplicateMutant => 26,
        K::TooManyMutantBytes => 27,
        K::MutantLoadFailed => 28,
        K::MutantBoundaryDiffers => 29,
        K::MutantIdentical => 30,
        K::MutantParamRefused => 31,
        K::RunRefused => 32,
        K::CompareRefused => 33,
        K::ReplayFailed => 34,
        K::WindowUncovered => 35,
        K::ReferenceOutOfRange => 36,
        K::ReferenceIncomplete => 37,
        K::SpecRefused => 38,
        K::UnknownIndicator => 39,
        K::IndicatorNotBoolean => 40,
        K::DuplicateOutput => 41,
        K::FrameRefused => 42,
        K::TooManySources => 43,
        K::TooManyOutputs => 44,
        K::SourceRefused => 45,
        K::UnitRefused => 46,
        K::TooManyIndicators => 47,
    }
}

#[test]
fn the_code_list_is_every_kind_in_declaration_order() {
    assert_eq!(VerifyErrorKind::ALL.len(), 48);
    for (index, kind) in VerifyErrorKind::ALL.iter().enumerate() {
        assert_eq!(declared_index(*kind), index, "{kind:?}");
    }
    let codes: Vec<&str> = VerifyErrorKind::ALL.iter().map(|k| k.code()).collect();
    assert_eq!(codes, VERIFY_ERROR_CODES);
}

#[test]
fn every_table_is_unique_lowercase_kebab_case() {
    for table in [
        VERIFY_ERROR_CODES,
        REPLAY_FAILURE_CAUSES,
        PARAM_REFUSAL_CLASSES,
        MUTANT_PARAM_REFUSAL_CAUSES,
        COMPARE_REFUSAL_CAUSES,
        crate::ENGINE_REFUSAL_CLASSES,
    ] {
        let mut seen = BTreeSet::new();
        for code in table {
            assert!(seen.insert(*code), "{code} twice");
            assert!(
                code.bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit()),
                "{code}"
            );
            assert!(!code.starts_with('-') && !code.ends_with('-'), "{code}");
        }
    }
}

#[test]
fn the_replay_causes_and_the_parameter_tables_are_the_notes() {
    assert_eq!(
        REPLAY_FAILURE_CAUSES,
        [
            "trace-too-large",
            "output-set-changed",
            "grid-not-increasing",
            "engine-setup",
            "source",
            "execution-modes-differ"
        ]
    );
    assert_eq!(
        PARAM_REFUSAL_CLASSES,
        ["param-range", "param-type", "param-structural"]
    );
    // The note's mutant causes (owner ruling of 2026-11-11): the three classes, then a parameter
    // the mutant lacks.
    assert_eq!(
        MUTANT_PARAM_REFUSAL_CAUSES,
        [
            "param-range",
            "param-type",
            "param-structural",
            "param-path-unknown"
        ]
    );
}

#[test]
fn the_compare_causes_are_the_ports_codes_then_the_self_enclosure_cause() {
    assert_eq!(
        COMPARE_REFUSAL_CAUSES.len(),
        crate::COMPARE_ERROR_CODES.len() + 1
    );
    assert_eq!(
        &COMPARE_REFUSAL_CAUSES[..crate::COMPARE_ERROR_CODES.len()],
        crate::COMPARE_ERROR_CODES
    );
    assert_eq!(
        COMPARE_REFUSAL_CAUSES.last(),
        Some(&"reference-outside-envelope")
    );
    use crate::{Axis, CompareError as E, SeriesEnd, SeriesRole};
    let every = [
        E::InvalidTolerance { name: "atolx" },
        E::LengthMismatch {
            series: SeriesRole::Test,
            x_len: 1,
            y_len: 2,
        },
        E::EmptySeries {
            series: SeriesRole::Reference,
        },
        E::TooManyPoints {
            series: SeriesRole::Reference,
            points: 2,
            limit: 1,
        },
        E::NonFiniteSample {
            series: SeriesRole::Test,
            axis: Axis::Y,
            index: 0,
        },
        E::XNotNonDecreasing {
            series: SeriesRole::Test,
            index: 1,
        },
        E::MismatchedEndpoints {
            end: SeriesEnd::First,
            reference: 0.0,
            test: 1.0,
        },
        E::WorkLimitExceeded { limit: 1 },
        E::LoopRemovalUndefined,
        E::NonFiniteEnvelope,
    ];
    for error in every {
        assert_eq!(compare_refusal_cause(&error), error.code());
    }
}

#[test]
fn a_code_shared_with_the_load_list_names_the_same_refusal() {
    // A window with no executed tick, and one mutant path twice, are each one refusal whether
    // load or the run finds it, so each has one word in both lists; they are the only two.
    assert_eq!(VerifyErrorKind::WindowUncovered.code(), "window-uncovered");
    assert_eq!(VerifyErrorKind::DuplicateMutant.code(), "duplicate-mutant");
    let shared: Vec<&str> = VERIFY_ERROR_CODES
        .iter()
        .copied()
        .filter(|code| crate::VECTOR_ERROR_CODES.contains(code))
        .collect();
    assert_eq!(shared, ["duplicate-mutant", "window-uncovered"]);
}

#[test]
fn a_refusal_carries_only_the_details_it_was_given() {
    let plain = VerifyError::new(
        VerifyErrorKind::UnknownInput,
        "scenarios[0].inputs.u",
        "none",
    );
    assert_eq!(plain.code(), "unknown-input");
    assert_eq!(plain.kind(), VerifyErrorKind::UnknownInput);
    assert_eq!(plain.subject(), "scenarios[0].inputs.u");
    assert_eq!(plain.detail(), "none");
    assert_eq!(plain.to_string(), "scenarios[0].inputs.u: none");
    assert_eq!(plain.path(), None);
    assert!(plain.candidates().is_empty());
    assert_eq!(plain.cause(), None);
    assert!(plain.diagnostic_codes().is_empty());
    let detailed = VerifyError::new(VerifyErrorKind::ReplayFailed, "scenarios[1]", "stopped")
        .with_path("urn:x#top.u")
        .with_candidates(vec!["a".to_owned(), "b".to_owned()])
        .with_cause("source")
        .with_diagnostic_codes(vec!["malformed-document"]);
    assert_eq!(detailed.path(), Some("urn:x#top.u"));
    assert_eq!(detailed.candidates(), ["a", "b"]);
    assert_eq!(detailed.cause(), Some("source"));
    assert_eq!(detailed.diagnostic_codes(), ["malformed-document"]);
}
