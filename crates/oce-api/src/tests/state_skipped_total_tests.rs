//! The skipped total in checkpoints and state snapshots (issue #1232).
//!
//! The frame driver keeps the total beside the previous time, so a checkpoint and a snapshot
//! carry both. No call moves it off `+0.0` yet and no block reads it, so a restore refuses any
//! other bits instead of installing a total this engine cannot honour. These images cannot come
//! from a run: the tests write the total into one.

use std::sync::Arc;

use crate::{
    Engine, EngineCheckpoint, EngineStateError, EngineStateSnapshot, ExecutionMode, OcError, Value,
};

const DELAY: &[u8] = include_bytes!("../../tests/fixtures/frame_delay.jsonld");

/// Every total but `+0.0` a snapshot's bytes can carry: a negative zero, a whole interval, the
/// smallest and largest magnitudes, and a negative one.
const OTHER_TOTALS: [f64; 6] = [-0.0, 900.0, f64::MIN_POSITIVE, 5e-324, -0.25, f64::MAX];

fn loaded(mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    engine.load_cxf(DELAY).unwrap();
    engine
}

fn run(engine: &mut Engine, times: &[f64]) {
    for &time in times {
        let inputs = [
            ("urn:frame:a", Value::Real(0.5)),
            ("urn:frame:b", Value::Real(2.0)),
        ];
        super::common::advance(engine, time, &inputs).unwrap();
    }
}

fn bytes(engine: &Engine) -> Vec<u8> {
    engine.state_snapshot().unwrap().into_bytes()
}

fn assert_refused(result: Result<(), OcError>, total: f64) {
    match result {
        Err(OcError::State(EngineStateError::InvalidBlockState { block, detail })) => {
            assert_eq!(block, "<engine>", "{total}");
            assert!(detail.contains("skipped total"), "{total}: {detail}");
        }
        other => panic!("{total}: expected InvalidBlockState, got {other:?}"),
    }
}

#[test]
fn a_restore_refuses_every_skipped_total_but_positive_zero_and_changes_nothing() {
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut source = loaded(mode);
        run(&mut source, &[0.0, 1.0]);
        let snapshot = source.state_snapshot().unwrap();
        let checkpoint = source.checkpoint().unwrap();
        assert_eq!(snapshot.image.skipped, 0.0f64.to_bits());
        assert_eq!(checkpoint.image.skipped, 0.0f64.to_bits());

        // A running engine, two frames past the checkpoint, and one fresh from its load.
        let mut running = loaded(mode);
        run(&mut running, &[0.0, 1.0, 2.0, 3.0]);
        let mut fresh = loaded(mode);
        let (before_running, before_fresh) = (bytes(&running), bytes(&fresh));
        for total in OTHER_TOTALS {
            let mut image = (*snapshot.image).clone();
            image.skipped = total.to_bits();
            let encoded = crate::state_codec::encode_snapshot(&image, false).unwrap();
            // The bytes decode: they are whole, and no model is involved yet.
            let decoded = EngineStateSnapshot::from_bytes(&encoded).unwrap();
            assert_eq!(decoded.image.skipped, total.to_bits());
            assert_refused(fresh.restore_state(&decoded), total);
            assert!(
                fresh.durable_restore_ready,
                "{total}: the window stays open"
            );

            let edited = EngineCheckpoint {
                image: Arc::new(image),
            };
            assert_refused(running.restore_checkpoint(&edited), total);
            assert_refused(fresh.restore_checkpoint(&edited), total);
            for engine in [&running, &fresh] {
                assert_eq!(engine.skipped.to_bits(), 0.0f64.to_bits(), "{total}");
            }
            assert_eq!(bytes(&running), before_running, "{total}");
            assert_eq!(bytes(&fresh), before_fresh, "{total}");
        }

        // The same engines take the captured total, and continue as the source does.
        fresh.restore_state(&snapshot).unwrap();
        running.restore_checkpoint(&checkpoint).unwrap();
        for engine in [&mut source, &mut fresh, &mut running] {
            run(engine, &[2.0]);
        }
        assert_eq!(bytes(&fresh), bytes(&source));
        assert_eq!(bytes(&running), bytes(&source));
    }
}

/// A checkpoint never passes through the decoder, so a non-finite total is refused by the same
/// check there.
#[test]
fn a_checkpoint_with_a_non_finite_skipped_total_is_refused() {
    let mut engine = loaded(ExecutionMode::Checked);
    run(&mut engine, &[0.0]);
    let before = bytes(&engine);
    for total in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut image = (*engine.checkpoint().unwrap().image).clone();
        image.skipped = total.to_bits();
        let edited = EngineCheckpoint {
            image: Arc::new(image),
        };
        assert_refused(engine.restore_checkpoint(&edited), total);
        assert_eq!(bytes(&engine), before, "{total}");
    }
}

/// What a restore would refuse is not captured either.
#[test]
fn a_capture_refuses_a_skipped_total_it_could_not_restore() {
    let mut engine = loaded(ExecutionMode::Reference);
    run(&mut engine, &[0.0]);
    engine.skipped = 900.0;
    assert_refused(engine.state_snapshot().map(drop), 900.0);
    assert_refused(engine.checkpoint().map(drop), 900.0);
    engine.skipped = 0.0;
    engine.state_snapshot().unwrap();
}
