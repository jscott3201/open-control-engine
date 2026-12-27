//! The text and the causes of each error case whose field had no name before issue #1387, as they
//! were recorded before it got one. A host logs these texts and walks the causes, so a name must
//! change neither.

use std::error::Error;

use oce_diag::{DiagCode, Diagnostic};
use oce_graph::frame::FrameRefusal;
use oce_model::Value;

use crate::{
    CompatibilityMismatch, ContentIdError, Engine, EngineStateError, OcError, ReplayError,
};

/// The texts of what `source()` gives, one after the other.
fn causes(error: &dyn Error) -> Vec<String> {
    std::iter::successors(error.source(), |&cause| cause.source())
        .map(ToString::to_string)
        .collect()
}

#[track_caller]
fn assert_texts(error: &dyn Error, text: &str, expected_causes: &[&str]) {
    assert_eq!(error.to_string(), text);
    assert_eq!(causes(error), expected_causes, "the causes of {text:?}");
}

#[test]
fn an_error_about_one_path_keeps_its_text_and_has_no_cause() {
    let path = || "urn:site#plant.TSup".to_owned();
    for (error, text) in [
        (
            OcError::UnknownPoint { path: path() },
            "unknown point/connector 'urn:site#plant.TSup'",
        ),
        (
            OcError::InputType { path: path() },
            "input type mismatch for 'urn:site#plant.TSup'",
        ),
        (
            OcError::FrameDuplicateInput { path: path() },
            "duplicate frame input 'urn:site#plant.TSup'",
        ),
        (
            OcError::FrameMissingInput { path: path() },
            "missing frame input 'urn:site#plant.TSup'",
        ),
        (
            OcError::InputNonFinite { path: path() },
            "non-finite Real value for input 'urn:site#plant.TSup'; the host must substitute a \
             finite value",
        ),
        (
            OcError::InputDomain { path: path() },
            "input value outside declared domain for 'urn:site#plant.TSup'",
        ),
    ] {
        assert_texts(&error, text, &[]);
        assert!(error.diagnostics().is_empty(), "{text}");
    }
}

/// `CheckedFrame` and `ParamsRefused` report no cause: their text already holds the one of the
/// error in them, and a host that prints the causes too would print it twice.
#[test]
fn a_refusal_whose_text_is_that_of_the_error_in_it_reports_no_cause() {
    assert_texts(
        &OcError::CheckedFrame {
            source: FrameRefusal::FrameTainted.into(),
        },
        "checked frame refused: a previous frame unwound during evaluation",
        &[],
    );
    let mut engine = Engine::new();
    let _ = engine
        .load_cxf(include_bytes!(
            "../../tests/fixtures/previous_time_layout/proof.jsonld"
        ))
        .expect("the document loads");
    engine.halt().expect("the engine halts");
    let refused = engine
        .set_params(&[
            ("urn:site#a", Value::Real(1.0)),
            ("urn:site#b", Value::Real(1.0)),
        ])
        .expect_err("no parameter has these paths");
    assert!(matches!(refused, OcError::ParamsRefused { .. }));
    assert_texts(
        &refused,
        "no parameter was changed: 'urn:site#a' is not a parameter; and 1 more cause",
        &[],
    );
    assert_texts(
        &ReplayError::DescriptorMismatch {
            source: CompatibilityMismatch::Build,
        },
        "replay descriptor: OCE package version mismatch",
        &[],
    );
}

#[test]
fn a_load_error_keeps_its_text_its_causes_and_its_findings() {
    let syntax = oce_cxf::parse_document(b"{").expect_err("this is no JSON");
    assert_texts(
        &OcError::Cxf { source: syntax },
        "CXF ingest error: CXF JSON parse error: EOF while parsing an object at line 1 column 1",
        &[
            "CXF JSON parse error: EOF while parsing an object at line 1 column 1",
            "EOF while parsing an object at line 1 column 1",
        ],
    );

    let refused = || {
        let finding = Diagnostic::error(DiagCode::UnitQuantityMismatch, "refused");
        oce_validate::ValidationError::from_diagnostics(vec![finding])
    };
    let validate = OcError::Validate { source: refused() };
    assert_texts(
        &validate,
        "validation failed: validation failed with 1 shall-level diagnostic(s)",
        &["validation failed with 1 shall-level diagnostic(s)"],
    );
    assert_eq!(
        validate.diagnostics()[0].code,
        DiagCode::UnitQuantityMismatch
    );

    // The context adds the findings of the stages before, and no text of its own.
    let prior = Diagnostic::warning(DiagCode::AnalogCoercedToReal, "before");
    let context = validate.with_load_context(vec![prior]);
    assert!(matches!(context, OcError::LoadContext { .. }));
    assert_texts(
        &context,
        "validation failed: validation failed with 1 shall-level diagnostic(s)",
        &[
            "validation failed: validation failed with 1 shall-level diagnostic(s)",
            "validation failed with 1 shall-level diagnostic(s)",
        ],
    );
    let codes: Vec<DiagCode> = context.all_diagnostics().map(|found| found.code).collect();
    assert_eq!(
        codes,
        [
            DiagCode::AnalogCoercedToReal,
            DiagCode::UnitQuantityMismatch
        ]
    );

    let build = Engine::new()
        .load_cxf(include_bytes!("fixtures/extract_signal_block_loop.jsonld"))
        .expect_err("the document has an algebraic loop");
    let OcError::Build { source: cause, .. } = &build else {
        panic!("expected a build error, got {build:?}");
    };
    let text = cause.to_string();
    assert!(
        text.starts_with("block-granularity algebraic loop: "),
        "{text}"
    );
    assert_texts(
        &build,
        &format!("model build/schedule error: {text}"),
        &[&text],
    );
}

#[test]
fn an_error_of_the_state_the_blob_or_the_content_id_keeps_its_text_and_its_cause() {
    assert_texts(
        &OcError::State {
            source: EngineStateError::NotPristine,
        },
        &EngineStateError::NotPristine.to_string(),
        &[],
    );
    let blob = oce_graph::blob::decode(b"OCEB").err();
    let blob = blob.expect("this is no blob");
    assert_texts(
        &OcError::Blob { source: blob },
        "compiled-schedule blob: malformed blob at byte 4: Truncated",
        &["malformed blob at byte 4: Truncated"],
    );
    assert_texts(
        &OcError::ContentId {
            source: ContentIdError::MalformedModel,
        },
        "canonical content id: the model's references are inconsistent",
        &["the model's references are inconsistent"],
    );
}
