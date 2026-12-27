//! What a receipt says of a mode is read off a trace of that mode, and each kind of refusal is
//! spelled whole.

use std::sync::Arc;

use oce_api::{
    ExecutionMode, NonFiniteInputPolicy, NumericExpression, NumericKind, NumericOrigin,
    NumericPass, NumericSite,
};
use oce_replay::{EngineRefusal, RefusalCause, Trace};

use super::{
    CheckedRefusal, CheckedRun, ExecutionModes, checked_json, execution_mode_name, modes_json,
};
use crate::checked_run::tests::traces;
use crate::refused_replay::replay;

const RATIO: &[u8] = include_bytes!("../tests/fixtures/subjects/ratio_alarm.cxf.json");

/// The two traces of the ratio subject with `den` 1, then 0 from tick 3.
fn stopped() -> [Trace; 2] {
    traces(
        60,
        r#""num": 5.0, "den": [{"t": 0, "value": 1.0}, {"t": 180, "value": 0.0}]"#,
        RATIO,
    )
}

fn refusal() -> CheckedRefusal {
    let [_, checked] = stopped();
    CheckedRun::of(&checked)
        .and_then(|run| run.refusal)
        .expect("a refused frame")
}

#[test]
fn a_mode_is_named_only_by_a_trace_that_ran_in_it() {
    let [reference, checked] = stopped();
    let modes = |traces: &[&Trace]| ExecutionModes::of(traces);
    let both = [ExecutionMode::Reference, ExecutionMode::Checked];
    assert_eq!(modes(&[&reference, &checked]).as_slice(), both);
    assert_eq!(
        modes(&[&reference, &reference]).as_slice(),
        [ExecutionMode::Reference],
        "Reference twice is not both"
    );
    assert!(!modes(&[&reference]).contains(ExecutionMode::Checked));
    assert!(modes(&[]).as_slice().is_empty());
    // A receipt covers a mode when every scenario ran in it.
    let one = modes(&[&reference, &checked]).common(&modes(&[&reference]));
    assert_eq!(one.as_slice(), [ExecutionMode::Reference]);
    let all = modes(&[&reference, &checked]).common(&modes(&[&reference, &checked]));
    assert_eq!(all.as_slice(), both);
}

#[test]
fn a_reference_trace_is_no_checked_run() {
    let [reference, checked] = stopped();
    assert!(CheckedRun::of(&reference).is_none());
    let run = CheckedRun::of(&checked).expect("a Checked trace");
    assert_eq!((run.frames.executed, run.frames.refused), (3, 1));
}

#[test]
fn modes_are_spelled_as_oce_replay_spells_them() {
    assert_eq!(execution_mode_name(ExecutionMode::Reference), "reference");
    assert_eq!(execution_mode_name(ExecutionMode::Checked), "checked");
    let [reference, checked] = stopped();
    let text = modes_json(&ExecutionModes::of(&[&reference, &checked])).to_document();
    assert_eq!(text, "[\n  \"reference\",\n  \"checked\"\n]\n");
}

#[test]
fn a_block_refusal_is_written_whole_in_both_forms() {
    let refusal = refusal();
    assert_eq!(
        refusal.to_string(),
        "t = 180 s (tick 3), numeric: positive-infinity at urn:verify:ratio#top.ratio, \
         CDL.Reals.Divide (block 0), emit, output port 0"
    );
    let [_, checked] = stopped();
    let text = checked_json(&CheckedRun::of(&checked).expect("Checked")).to_document();
    let json: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(
        json,
        serde_json::json!({
            "frames": {"executed": 3, "refused": 1, "substituted": 0},
            "refusal": {
                "block": "CDL.Reals.Divide",
                "block_index": 0,
                "pass": "emit",
                "refusal": "numeric",
                "site": "output port 0",
                "subject": "urn:verify:ratio#top.ratio",
                "t": 180.0,
                "tick": 3,
                "value": "positive-infinity",
            }
        })
    );
}

/// The refusal above with its fault rewritten.
fn with_fault(kind: NumericKind, origin: NumericOrigin, subject: Option<&str>) -> CheckedRefusal {
    let mut refusal = refusal();
    let numeric = refusal.numeric.as_mut().expect("a numeric refusal");
    numeric.subject = subject.map(Arc::from);
    numeric.fault.kind = kind;
    numeric.fault.origin = origin;
    refusal
}

#[test]
fn every_value_pass_and_site_has_its_own_word() {
    let refused = refusal().numeric.expect("a numeric refusal").fault.origin;
    let block = |named_pass, named_site| {
        let mut origin = refused;
        let NumericOrigin::Block {
            index, pass, site, ..
        } = &mut origin
        else {
            panic!("expected a refusal in a block, got {origin:?}");
        };
        (*index, *pass, *site) = (7, named_pass, named_site);
        origin
    };
    for (kind, value) in [
        (NumericKind::Nan, "nan"),
        (NumericKind::PositiveInfinity, "positive-infinity"),
        (NumericKind::NegativeInfinity, "negative-infinity"),
    ] {
        let refusal = with_fault(kind, block(NumericPass::Emit, NumericSite::Output(0)), None);
        assert_eq!(refusal.value(), Some(value));
    }
    for (pass, name) in [
        (NumericPass::Seed, "seed"),
        (NumericPass::StateEntry, "state-entry"),
        (NumericPass::Advance, "advance"),
        (NumericPass::Emit, "emit"),
        (NumericPass::Update, "update"),
        (NumericPass::Commit, "commit"),
    ] {
        let refusal = with_fault(NumericKind::Nan, block(pass, NumericSite::Input(1)), None);
        assert_eq!(refusal.pass(), Some(name));
        assert_eq!(refusal.block_index(), Some(7));
    }
    for (site, name) in [
        (NumericSite::Input(1), "input port 1".to_owned()),
        (NumericSite::Output(2), "output port 2".to_owned()),
        (NumericSite::InternalWord(3), "internal word 3".to_owned()),
        (
            NumericSite::Expression(NumericExpression::ALL[0]),
            format!("expression {}", NumericExpression::ALL[0].as_str()),
        ),
    ] {
        // The same words as the engine's own message.
        assert_eq!(site.to_string(), name);
        let refusal = with_fault(NumericKind::Nan, block(NumericPass::Update, site), None);
        assert_eq!(refusal.site(), Some(name));
    }
}

#[test]
fn a_boundary_or_unnamed_refusal_leaves_out_what_the_engine_did_not_give() {
    let trace = replay(0.0, &[[f64::INFINITY, 1.0]], |options| {
        options.non_finite = NonFiniteInputPolicy::Admit;
    })
    .unwrap();
    let RefusalCause::Engine {
        numeric: Some(numeric),
        ..
    } = &trace.refusals()[0].cause
    else {
        panic!("expected a numeric refusal, got {:?}", trace.refusals());
    };
    let boundary = with_fault(NumericKind::Nan, numeric.fault.origin, Some("urn:x#top.u"));
    assert_eq!(boundary.site().as_deref(), Some("boundary input 0"));
    assert_eq!((boundary.block(), boundary.block_index()), (None, None));
    assert_eq!(boundary.pass(), None);
    assert_eq!(
        boundary.to_string(),
        "t = 180 s (tick 3), numeric: nan at urn:x#top.u, boundary input 0"
    );
    let mut plain = refusal();
    plain.numeric = None;
    plain.refusal = EngineRefusal::InputDomain;
    assert_eq!(plain.to_string(), "t = 180 s (tick 3), input-domain");
    let text = super::refusal_json(&plain).to_document();
    let json: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(
        json,
        serde_json::json!({"t": 180.0, "tick": 3, "refusal": "input-domain"})
    );
}
