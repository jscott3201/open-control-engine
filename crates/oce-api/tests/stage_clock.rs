//! Whole-frame Stage admission from fresh, uninterrupted and restored runs.

use crate::stage_settled_state::{DOCUMENT, frame};
use oce_api::{Engine, ExecutionMode, OcError, Value};
use oce_graph::{
    blob::{CheckedExecutable, Executable},
    frame::{CheckedFrameError, FrameRefusal},
};

const KEY: &str = "http://example.org#stage_settled.u";
const P: f64 = 9_007_199_254_740_992.0;
const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

#[test]
fn a_downstream_assertion_warns_only_on_the_accepted_retry() {
    // Stage -> y > 0 -> Assert. A first frame emits zero even at high demand.
    let doc = DOCUMENT.replace(
        r#""S231:containsBlock": ["#,
        r#""S231:containsBlock": [{"@id":"urn:positive"},{"@id":"urn:assert"},"#,
    ).replace(
        r#""S231:isConnectedTo": [{"@id": "http://example.org#stage_settled.y"}]"#,
        r#""S231:isConnectedTo": [{"@id":"urn:positive.u"},{"@id":"http://example.org#stage_settled.y"}]"#,
    ).replace(r#""@graph": ["#,r#""@graph": [
        {"@id":"urn:positive","@type":"http://example.org#Buildings.Controls.OBC.CDL.Integers.GreaterThreshold",
         "S231:hasInput":{"@id":"urn:positive.u"},"S231:hasOutput":{"@id":"urn:positive.y"}},
        {"@id":"urn:positive.u","@type":"S231:IntegerInput","S231:isOfDataType":{"@id":"S231:Integer"}},
        {"@id":"urn:positive.y","@type":"S231:BooleanOutput","S231:isOfDataType":{"@id":"S231:Boolean"},
         "S231:isConnectedTo":{"@id":"urn:assert.u"}},
        {"@id":"urn:assert","@type":"http://example.org#Buildings.Controls.OBC.CDL.Utilities.Assert",
         "S231:hasInput":{"@id":"urn:assert.u"},"S231:hasParameter":{"@id":"urn:assert.message"}},
        {"@id":"urn:assert.u","@type":"S231:BooleanInput","S231:isOfDataType":{"@id":"S231:Boolean"}},
        {"@id":"urn:assert.message","@type":"S231:Parameter","S231:isOfDataType":{"@id":"S231:String"},
         "S231:value":"\"no stage\""},
    "#);
    let input = &[Value::Real(0.8)];
    for mode in MODES {
        let mut engine = load(mode, &doc);
        let slots = engine.frame_slots().unwrap();
        refuse(&mut engine, P);
        let done = engine.execute_slots(&slots, P + 2.0, input).unwrap();
        assert_eq!(done.diagnostics().len(), 1);
        assert_eq!(done.sequence(), 1);
    }
    let bytes = load(ExecutionMode::Reference, &doc)
        .compile_blob()
        .unwrap()
        .bytes;
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let error = FrameRefusal::ModelTimeUnrepresentable { now: P };
    assert_eq!(reference.execute_frame(P, input, &Silent), Err(error));
    assert_eq!(
        checked.execute_frame(P, input, &Silent),
        Err(CheckedFrameError::Admission(error))
    );
    assert_eq!(
        reference.execute_frame(P + 2.0, input, &oce_blocks::NoopDiagnostics),
        Ok(1)
    );
    assert_eq!(
        checked.execute_frame(P + 2.0, input, &oce_blocks::NoopDiagnostics),
        Ok(1)
    );
}

fn load(mode: ExecutionMode, doc: &str) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    engine.load_cxf(doc.as_bytes()).unwrap();
    engine
}

fn refuse(engine: &mut Engine, t: f64) {
    let before = engine.state_snapshot().unwrap();
    let slots = engine.frame_slots().unwrap();
    // Quiet, persistent top, false settlement, recoverable middle (n=3),
    // non-finite input and missing input. The clock wins even over key binding.
    for u in [0.0, 0.8, 0.1, 0.33, f64::NAN] {
        for error in [
            engine.prepare_frame(t, &[(KEY, Value::Real(u))]).err(),
            engine
                .prepare_frame(t, &[("unknown", Value::Real(u))])
                .err(),
            engine
                .prepare_frame(t, &[(KEY, Value::Real(u)), (KEY, Value::Real(u))])
                .err(),
            engine.prepare_frame(t, &[]).err(),
            engine.execute_slots(&slots, t, &[Value::Real(u)]).err(),
            engine.execute_slots(&slots, t, &[]).err(),
        ] {
            assert!(
                matches!(error,Some(OcError::ModelTimeUnrepresentable { now }) if now.to_bits()==t.to_bits()),
                "{error:?}"
            );
        }
        assert_eq!(
            engine.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
    }
}

#[test]
fn startup_precedes_inputs_and_preserves_the_durable_restore_window() {
    for mode in MODES {
        for (doc, t) in [
            (DOCUMENT.to_owned(), -1e300),
            (DOCUMENT.to_owned(), 1e300),
            (DOCUMENT.to_owned(), oce_api::MAX_FRAME_TIME_MAGNITUDE),
            (DOCUMENT.to_owned(), -oce_api::MAX_FRAME_TIME_MAGNITUDE),
            (DOCUMENT.replace("\"1.0\"", "\"1e-9\""), 1.7e9),
            (DOCUMENT.replace("\"1.0\"", "\"1e-9\""), -1.7e9),
        ] {
            let mut source = load(mode, &doc);
            frame(&mut source, 0.0, 0.0);
            let mut target = load(mode, &doc);
            refuse(&mut target, t);
            assert!(matches!(
                target.prepare_frame(f64::MAX, &[]),
                Err(OcError::TimeOutOfRange { .. })
            ));
            target
                .restore_state(&source.state_snapshot().unwrap())
                .unwrap();
            assert!(matches!(
                target.prepare_frame(-1e300, &[]),
                Err(OcError::TimeRegression { .. })
            ));
            let plan = target
                .prepare_frame(1.0, &[(KEY, Value::Real(0.8))])
                .unwrap();
            let done = target.execute_frame(plan).unwrap();
            assert_eq!(done.sequence(), 1);
            assert!(done.outputs()[0].1.bit_eq(&Value::Integer(2)));
        }
    }
}

#[test]
fn ties_refuse_across_continuations_then_the_next_odd_clock_fires_once() {
    for mode in MODES {
        for doc in [DOCUMENT.to_owned(), DOCUMENT.replace("\"2\"", "\"3\"")] {
            for t in [P, -P - 4.0] {
                let mut live = load(mode, &doc);
                frame(&mut live, t - 2.0, 0.0);
                let snapshot = live.state_snapshot().unwrap();
                let checkpoint = live.checkpoint().unwrap();
                let mut expected = load(mode, &doc);
                frame(&mut expected, t - 2.0, 0.0);
                frame(&mut expected, t + 2.0, 0.8);
                let mut durable = load(mode, &doc);
                durable.restore_state(&snapshot).unwrap();
                let mut local = load(mode, &doc);
                local.restore_checkpoint(&checkpoint).unwrap();
                for (engine, seq) in [(&mut live, 2), (&mut durable, 1), (&mut local, 1)] {
                    refuse(engine, t);
                    let slots = engine.frame_slots().unwrap();
                    let done = engine
                        .execute_slots(&slots, t + 2.0, &[Value::Real(0.8)])
                        .unwrap();
                    assert_eq!(done.sequence(), seq);
                    assert!(done.diagnostics().is_empty());
                    assert_eq!(
                        engine.state_snapshot().unwrap().as_bytes(),
                        expected.state_snapshot().unwrap().as_bytes()
                    );
                }
            }
        }
    }
}

struct Silent;
impl oce_blocks::Diagnostics for Silent {
    fn warn(&self, _: &str, _: u32, _: oce_blocks::RuntimeWarningCode, _: &str, _: f64) {
        panic!("unexpected diagnostic");
    }
}

#[test]
fn both_blob_modes_preserve_the_entire_image_and_retry_after_word_import() {
    let bytes = load(ExecutionMode::Reference, DOCUMENT)
        .compile_blob()
        .unwrap()
        .bytes;
    macro_rules! run {
        ($ty:ty,$wrap:expr,$t:expr,$prefix:expr,$restore:expr) => {{
            let t: f64 = $t;
            let mut blob = <$ty>::from_blob(&bytes).unwrap();
            let mut control = <$ty>::from_blob(&bytes).unwrap();
            if $prefix {
                control
                    .execute_frame(t - 2.0, &[Value::Real(0.0)], &Silent)
                    .unwrap();
                blob.execute_frame(
                    t - 2.0,
                    &[Value::Real(if $restore { 0.8 } else { 0.0 })],
                    &Silent,
                )
                .unwrap();
                if $restore {
                    assert_ne!(blob.state_words(), control.state_words());
                    blob.restore_state_words(control.state_words()).unwrap();
                }
            }
            let before = blob.decoded().state.clone();
            let refusal = FrameRefusal::ModelTimeUnrepresentable { now: t };
            for inputs in [
                &[][..],
                &[Value::Real(0.0)],
                &[Value::Real(0.8)],
                &[Value::Real(f64::NAN)],
            ] {
                assert_eq!(
                    blob.execute_frame(t, inputs, &Silent),
                    Err(($wrap)(refusal))
                );
                assert_eq!(blob.sequence(), control.sequence());
                assert_eq!(blob.time(), control.time());
                let after = &blob.decoded().state;
                assert_eq!(after.t.to_bits(), before.t.to_bits());
                assert_eq!(after.words, before.words);
                for (a, b) in [
                    (&after.values, &before.values),
                    (&after.scratch, &before.scratch),
                ] {
                    assert_eq!(a.len(), b.len());
                    assert!(a.iter().zip(b).all(|(x, y)| x.bit_eq(y)));
                }
            }
            let input = &[Value::Real(0.8)];
            let seq = control.execute_frame(t + 2.0, input, &Silent).unwrap();
            assert_eq!(blob.execute_frame(t + 2.0, input, &Silent), Ok(seq));
            assert_eq!(blob.state_words(), control.state_words());
            assert!(blob.output(0).unwrap().bit_eq(control.output(0).unwrap()));
        }};
    }
    for t in [P, -P - 4.0] {
        for (prefix, restore) in [(false, false), (true, false), (true, true)] {
            run!(Executable, std::convert::identity, t, prefix, restore);
            run!(
                CheckedExecutable,
                CheckedFrameError::Admission,
                t,
                prefix,
                restore
            );
        }
    }
}

#[test]
fn signed_zero_holds_still_latch_on_an_epoch_too_large_for_one_second() {
    for mode in MODES {
        for hold in ["0.0", "-0.0"] {
            let mut engine = load(mode, &DOCUMENT.replace("\"1.0\"", &format!("\"{hold}\"")));
            for (u, y) in [(0.0, 0), (0.8, 2), (-1.0, 2)] {
                assert_eq!(frame(&mut engine, P, u), y);
            }
            assert_eq!(engine.state_words()[6], 1);
            engine.state_snapshot().unwrap();
        }
    }
}
