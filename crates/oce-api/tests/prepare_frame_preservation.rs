//! Fresh and advanced stateful refusal image controls. Snapshot bytes include connector values,
//! words and both clocks; output/watch comparisons are separate. Expected refusal classes and
//! bounds are authored here, not derived from the implementation. No frame-execution claim.

use oce_api::{Engine, EngineCheckpoint, EngineStateError, OcError, Value};

const MODEL: &[u8] = include_bytes!("fixtures/frame_delay.jsonld");
const A: &str = "urn:frame:a";
const B: &str = "urn:frame:b";
const Y: &str = "urn:frame:y";

fn complete() -> Vec<(&'static str, Value)> {
    vec![(A, Value::Real(-0.0)), (B, Value::Real(2.0))]
}

#[test]
fn every_refusal_preserves_fresh_and_advanced_stateful_images() {
    for advanced in [false, true] {
        let mut engine = Engine::new();
        // Isolate declared bounds: NaN must fail on bounded A but pass on unbounded B.
        engine.set_non_finite_input_policy(oce_api::NonFiniteInputPolicy::Admit);
        let (report, _) = engine.load_cxf(MODEL).unwrap();
        assert_eq!(report.stateful_blocks, 1);
        assert!(report.warnings.is_empty());
        if advanced {
            for time in [0.0, 4.0] {
                let plan = engine
                    .prepare_frame(time, &[(A, Value::Real(0.5)), (B, Value::Real(2.0))])
                    .unwrap();
                engine.execute_frame(plan).unwrap();
            }
        }
        let snapshot = engine.state_snapshot().unwrap();
        let checkpoint = engine.checkpoint().unwrap();
        let checkpoint_before = checkpoint_image(&checkpoint);
        let output = engine.get_output(Y).unwrap();
        let watched = engine.watch(&[Y, "urn:frame:delay.y"]).unwrap();
        let mut cases = vec![
            (
                4.0,
                vec![(A, Value::Real(0.0)), (A, Value::Real(0.0))],
                "duplicate",
            ),
            (4.0, vec![(B, Value::Real(2.0))], "missing"),
            (
                4.0,
                vec![
                    (A, Value::Real(0.0)),
                    (B, Value::Real(0.0)),
                    ("unknown", Value::Real(0.0)),
                ],
                "unknown",
            ),
            (4.0, vec![(Y, Value::Real(0.0))], "direction"),
            (
                4.0,
                vec![("urn:frame:delay.u", Value::Real(0.0))],
                "direction",
            ),
            (
                4.0,
                vec![(A, Value::Boolean(false)), (B, Value::Real(0.0))],
                "type",
            ),
            (
                4.0,
                vec![(A, Value::Real(2.0)), (B, Value::Real(0.0))],
                "domain",
            ),
            (
                4.0,
                vec![(A, Value::Real(f64::NAN)), (B, Value::Real(0.0))],
                "domain",
            ),
            (
                4.0,
                vec![(A, Value::Real(f64::INFINITY)), (B, Value::Real(0.0))],
                "domain",
            ),
            (
                4.0,
                vec![(A, Value::Real(f64::NEG_INFINITY)), (B, Value::Real(0.0))],
                "domain",
            ),
            (f64::NAN, complete(), "time"),
            (f64::INFINITY, complete(), "time"),
            (f64::NEG_INFINITY, complete(), "time"),
            (f64::MAX, complete(), "range"),
            (1.0e305, complete(), "representability"),
        ];
        if advanced {
            cases.push((3.0, complete(), "regression"));
        }
        for (time, entries, kind) in cases {
            let error = engine.prepare_frame(time, &entries).unwrap_err();
            match kind {
                "duplicate" => {
                    assert!(matches!(error, OcError::FrameDuplicateInput { path: p, .. } if p == A))
                }
                "missing" => {
                    assert!(matches!(error, OcError::FrameMissingInput { path: p, .. } if p == A))
                }
                "unknown" => assert!(
                    matches!(error, OcError::FrameUnknownInput { prefix, .. } if prefix == "unknown")
                ),
                "direction" => assert!(matches!(error, OcError::FrameNotInput { .. })),
                "type" => assert!(matches!(error, OcError::InputType { path: p, .. } if p == A)),
                "domain" => {
                    assert!(matches!(error, OcError::InputDomain { path: p, .. } if p == A))
                }
                "time" => assert!(
                    matches!(error, OcError::NonFiniteTime { now, .. } if now.to_bits() == time.to_bits())
                ),
                "range" => {
                    assert!(matches!(error, OcError::TimeOutOfRange { now, .. } if now == f64::MAX))
                }
                "representability" => {
                    assert!(matches!(error, OcError::ModelTimeUnrepresentable { .. }))
                }
                "regression" => assert!(matches!(error, OcError::TimeRegression { .. })),
                _ => unreachable!(),
            }
            assert_eq!(
                engine.state_snapshot().unwrap().as_bytes(),
                snapshot.as_bytes(),
                "{kind}"
            );
            assert!(engine.get_output(Y).unwrap().bit_eq(&output));
            for ((key, before), (after_key, after)) in watched
                .iter()
                .zip(engine.watch(&[Y, "urn:frame:delay.y"]).unwrap())
            {
                assert_eq!(*key, after_key);
                assert!(before.bit_eq(&after));
            }
            assert_eq!(
                checkpoint_image(&engine.checkpoint().unwrap()),
                checkpoint_before
            );
        }
        for value in [-1.0, -0.0, 0.0, f64::from_bits(1), f64::MIN_POSITIVE, 1.0] {
            engine
                .prepare_frame(4.0, &[(A, Value::Real(value)), (B, Value::Real(f64::NAN))])
                .unwrap();
        }
        assert_eq!(
            engine.state_snapshot().unwrap().as_bytes(),
            snapshot.as_bytes()
        );
        if !advanced {
            engine.restore_state(&snapshot).unwrap();
        }
        engine.restore_checkpoint(&checkpoint).unwrap();
        assert_eq!(
            engine.state_snapshot().unwrap().as_bytes(),
            snapshot.as_bytes()
        );
    }
}

#[test]
fn unloaded_and_pending_edits_are_distinct_from_an_empty_complete_schema() {
    let mut engine = Engine::new();
    assert!(matches!(
        engine.prepare_frame(f64::NAN, &[]),
        Err(OcError::State {
            source: EngineStateError::NoLoadedModel,
            ..
        })
    ));
    assert!(matches!(
        engine.input_definitions(),
        Err(OcError::State {
            source: EngineStateError::NoLoadedModel,
            ..
        })
    ));
    let _ = engine.load_cxf(MODEL).unwrap();
    engine.halt().unwrap();
    engine
        .set_param("urn:frame:delay.samplePeriod", Value::Real(2.0))
        .unwrap();
    assert!(matches!(
        engine.prepare_frame(f64::NAN, &[]),
        Err(OcError::State {
            source: EngineStateError::PendingParameterEdits,
            ..
        })
    ));
    let _ = engine.resume().unwrap();
    engine.prepare_frame(0.0, &complete()).unwrap();
}

fn checkpoint_image(checkpoint: &EngineCheckpoint) -> Vec<u8> {
    // The checkpoint is intentionally opaque. Observe its entire restored image in a separate
    // compatible engine, without closing the tested engine's fresh durable-restore window.
    let mut observer = Engine::new();
    let _ = observer.load_cxf(MODEL).unwrap();
    observer.restore_checkpoint(checkpoint).unwrap();
    observer.state_snapshot().unwrap().into_bytes()
}
