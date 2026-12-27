//! What a host sees in its log when an engine refuses, for one error of each kind: the message
//! holds the text of each cause, so the causes add nothing to it. The guide's section "Log an
//! error" gives this as advice, and a change here changes that section.

use std::error::Error;

use crate::{Engine, OcError, Value};

/// A document that loads.
const PROOF: &[u8] = include_bytes!("../../tests/fixtures/previous_time_layout/proof.jsonld");
/// A document with an algebraic loop, which a warning comes before.
const LOOP_AFTER_WARNING: &[u8] = include_bytes!("fixtures/analog_warning_algebraic_loop.jsonld");

/// One refusal of each kind, with the number of causes that `source()` gives for it.
fn refusals() -> Vec<(Box<dyn Error>, usize)> {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(PROOF).expect("the document loads");
    engine.halt().expect("the engine halts");
    let mut set = |path: &str| engine.set_param(path, Value::Real(1.0)).unwrap_err();
    let unknown = set("urn:site#a");
    let changes = ["urn:site#a", "urn:site#b"].map(|path| (path, Value::Real(1.0)));
    let several = engine.set_params(&changes).unwrap_err();

    let new = Engine::new;
    let syntax = new().load_cxf(b"{").unwrap_err();
    let after_warning = new().load_cxf(LOOP_AFTER_WARNING).unwrap_err();
    let with_receipt = new().load_cxf_with_receipt(b"{").unwrap_err();
    let blob = crate::inspect_blob(b"OCEB").unwrap_err();
    let no_model = new().state_snapshot().unwrap_err();

    assert!(matches!(unknown, OcError::UnknownPoint { .. }));
    assert!(matches!(several, OcError::ParamsRefused { .. }));
    assert!(matches!(syntax, OcError::Cxf { .. }));
    assert!(matches!(after_warning, OcError::LoadContext { .. }));
    assert!(matches!(blob, OcError::Blob { .. }));
    assert!(matches!(no_model, OcError::State { .. }));
    vec![
        (Box::new(unknown), 0),       // has no cause
        (Box::new(several), 0),       // prints what it wraps and reports no cause
        (Box::new(no_model), 0),      // passes on the text and the causes of what it wraps
        (Box::new(blob), 1),          // prints its cause and reports it
        (Box::new(syntax), 2),        // the same, and so does the cause
        (Box::new(after_warning), 2), // passes on the text, and reports the error with that text
        (Box::new(with_receipt), 3),  // the same, for the error of a load with a receipt
    ]
}

#[test]
fn the_message_of_a_refusal_holds_the_text_of_each_cause() {
    for (error, count) in refusals() {
        let message = error.to_string();
        let chain: Vec<String> = std::iter::successors(error.source(), |&cause| cause.source())
            .map(ToString::to_string)
            .collect();
        assert_eq!(chain.len(), count, "{message}: {chain:#?}");
        for cause in chain {
            assert!(message.contains(&cause), "{message} leaves out {cause}");
        }
    }
}

#[test]
fn the_message_of_a_refusal_leaves_out_findings_and_further_causes() {
    let refused = Engine::new().load_cxf(LOOP_AFTER_WARNING).unwrap_err();
    let message = refused.to_string();
    let findings: Vec<_> = refused.all_diagnostics().collect();
    assert_eq!(findings.len(), 1);
    assert!(!message.contains(&findings[0].message), "{message}");

    let (several, _) = refusals().swap_remove(1);
    let several = several.downcast::<OcError>().expect("a facade error");
    let OcError::ParamsRefused { source, .. } = *several else {
        panic!("expected a refused list of changes");
    };
    assert!(source.to_string().ends_with("; and 1 more cause"));
    assert_eq!(source.refusals().count(), 2);
}
