//! `Engine::last_frame_time` over the life of a run: the bits of the last accepted frame's time,
//! what moves them, what clears them and what leaves them alone.
//!
//! The expected value is the time this file submitted, so no test asks the engine what to expect.
//! Times are compared as bits: `-0.0 == 0.0`, and a NaN equals nothing.

use oce_api::{
    Engine, EngineStateError, EngineStateSnapshot, ExecutionMode, MAX_FRAME_TIME_MAGNITUDE,
    OcError, Value,
};

use crate::divide_stage;

/// Stateful, with one Real input and a tunable constant.
const MODEL: &[u8] = include_bytes!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const INPUT: &str = "http://example.org#MinLoop.uSet";
const GAIN: &str = "http://example.org#MinLoop.con.k";
/// A document that fails to parse, and one that fails the validator after it parsed.
const REFUSED_DOCUMENTS: [&[u8]; 2] = [
    b"not a document",
    include_bytes!("../../oce-cxf/tests/fixtures/invalid/unit_mismatch.jsonld"),
];
const MODES: [ExecutionMode; 2] = [ExecutionMode::Checked, ExecutionMode::Reference];

fn loaded(mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(MODEL).unwrap();
    engine
}

/// The two ways to run a frame.
#[derive(Clone, Copy, Debug)]
enum Entry {
    Named,
    Slots,
}

const ENTRIES: [Entry; 2] = [Entry::Named, Entry::Slots];

fn submit(engine: &mut Engine, entry: Entry, time: f64, input: Value) -> Result<(), OcError> {
    match entry {
        Entry::Named => {
            let plan = engine.prepare_frame(time, &[(INPUT, input)])?;
            engine.execute_frame(plan).map(drop)
        }
        Entry::Slots => {
            let slots = engine.frame_slots()?;
            engine.execute_slots(&slots, time, &[input]).map(drop)
        }
    }
}

fn run(engine: &mut Engine, entry: Entry, time: f64) {
    submit(engine, entry, time, Value::Real(1.0)).unwrap();
}

#[track_caller]
fn assert_last(engine: &Engine, expected: Option<f64>) {
    assert_eq!(
        engine.last_frame_time().map(f64::to_bits),
        expected.map(f64::to_bits),
        "{:?} is not {expected:?}",
        engine.last_frame_time()
    );
}

#[test]
fn an_engine_without_a_frame_has_no_last_time() {
    for mode in MODES {
        assert_last(&Engine::with_execution_mode(mode), None);
        assert_last(&loaded(mode), None);
    }
}

#[test]
fn an_accepted_frame_sets_the_bits_the_host_submitted() {
    // A negative clock, both zeros (equal times with different bits), an equal time again, times
    // that decimal text cannot spell, and UNIX epoch seconds.
    let times = [
        -2.5,
        -0.0,
        0.0,
        0.1 + 0.2,
        0.1 + 0.2,
        (0.1_f64 + 0.2).next_up(),
        1.7e9 + 1.0 / 3.0,
    ];
    for mode in MODES {
        for entry in ENTRIES {
            let mut engine = loaded(mode);
            for time in times {
                run(&mut engine, entry, time);
                assert_last(&engine, Some(time));
            }
        }
    }
}

#[test]
fn preparing_a_frame_does_not_move_the_last_time() {
    for mode in MODES {
        let mut engine = loaded(mode);
        let first = engine
            .prepare_frame(5.0, &[(INPUT, Value::Real(1.0))])
            .unwrap();
        assert_last(&engine, None);
        engine.execute_frame(first).unwrap();
        let _unused = engine
            .prepare_frame(9.0, &[(INPUT, Value::Real(1.0))])
            .unwrap();
        assert_last(&engine, Some(5.0));
    }
}

#[test]
fn a_refused_frame_leaves_the_last_time() {
    let refused = [
        (4.0, Value::Real(1.0)),
        (5.0_f64.next_down(), Value::Real(1.0)),
        (f64::NAN, Value::Real(1.0)),
        (f64::INFINITY, Value::Real(1.0)),
        (MAX_FRAME_TIME_MAGNITUDE.next_up(), Value::Real(1.0)),
        (6.0, Value::Real(f64::NAN)),
        (6.0, Value::Boolean(true)),
    ];
    for mode in MODES {
        for entry in ENTRIES {
            let mut engine = loaded(mode);
            // Before the first frame a refusal leaves no time behind.
            for (time, input) in refused.iter().skip(2) {
                assert!(submit(&mut engine, entry, *time, input.clone()).is_err());
                assert_last(&engine, None);
            }
            run(&mut engine, entry, 5.0);
            for (time, input) in &refused {
                assert!(
                    submit(&mut engine, entry, *time, input.clone()).is_err(),
                    "{entry:?} {time} {input:?}"
                );
                assert_last(&engine, Some(5.0));
            }
            // The refusals cost nothing: the next frame runs and is recorded.
            run(&mut engine, entry, 6.0);
            assert_last(&engine, Some(6.0));
        }
    }
}

#[test]
fn a_frame_refused_after_its_evaluation_leaves_the_last_time() {
    // Checked execution evaluates the frame, finds a division by zero and discards the attempt.
    for named in [true, false] {
        let mut engine = divide_stage::loaded(ExecutionMode::Checked);
        divide_stage::frame(&mut engine, named, 0.25, 0.0, 1.0).unwrap();
        assert!(matches!(
            divide_stage::frame(&mut engine, named, 1.0, 1.0, 0.0),
            Err(OcError::Numeric { .. })
        ));
        assert_last(&engine, Some(0.25));
    }
}

#[test]
fn a_restore_from_a_checkpoint_installs_the_captured_time() {
    let captured = 1.7e9 + 1.0 / 3.0;
    for mode in MODES {
        for entry in ENTRIES {
            let mut engine = loaded(mode);
            let before_any_frame = engine.checkpoint().unwrap();
            run(&mut engine, entry, captured);
            let checkpoint = engine.checkpoint().unwrap();
            run(&mut engine, entry, captured + 60.0);
            // Back on the same engine, and onto one that holds no frame.
            engine.restore_checkpoint(&checkpoint).unwrap();
            assert_last(&engine, Some(captured));
            let mut other = loaded(mode);
            other.restore_checkpoint(&checkpoint).unwrap();
            assert_last(&other, Some(captured));
            // An image from before the first frame carries no time.
            engine.restore_checkpoint(&before_any_frame).unwrap();
            assert_last(&engine, None);
        }
    }
}

#[test]
fn a_restore_from_a_durable_snapshot_installs_the_captured_time() {
    for mode in MODES {
        for captured in [None, Some(-0.0), Some(0.1 + 0.2), Some(1.7e9 + 1.0 / 3.0)] {
            let mut source = loaded(mode);
            if let Some(time) = captured {
                run(&mut source, Entry::Slots, time);
            }
            let bytes = source.state_snapshot().unwrap().into_bytes();
            let snapshot = EngineStateSnapshot::from_bytes(&bytes).unwrap();
            // The two modes exchange snapshots, so each target mode must read the same bits.
            for target_mode in MODES {
                let mut target = loaded(target_mode);
                target.restore_state(&snapshot).unwrap();
                assert_last(&target, captured);
            }
        }
    }
}

#[test]
fn a_refused_restore_leaves_the_last_time() {
    for mode in MODES {
        let mut source = loaded(mode);
        run(&mut source, Entry::Named, 3.0);
        let snapshot = source.state_snapshot().unwrap();
        let mut engine = loaded(mode);
        run(&mut engine, Entry::Named, 5.0);
        assert!(matches!(
            engine.restore_state(&snapshot),
            Err(OcError::State {
                source: EngineStateError::DurableTargetAdvanced,
                ..
            })
        ));
        assert_last(&engine, Some(5.0));
        let other_model = divide_stage::loaded(mode).checkpoint().unwrap();
        assert!(engine.restore_checkpoint(&other_model).is_err());
        assert_last(&engine, Some(5.0));
    }
}

#[test]
fn a_reload_clears_the_last_time_only_when_it_succeeds() {
    for mode in MODES {
        let mut engine = loaded(mode);
        run(&mut engine, Entry::Slots, 5.0);
        for document in REFUSED_DOCUMENTS {
            assert!(engine.load_cxf(document).is_err());
            assert_last(&engine, Some(5.0));
        }
        // The run the refused reloads left behind goes on from its own time.
        assert!(matches!(
            submit(&mut engine, Entry::Slots, 4.0, Value::Real(1.0)),
            Err(OcError::TimeRegression { .. })
        ));
        let _ = engine.load_cxf(MODEL).unwrap();
        assert_last(&engine, None);
        run(&mut engine, Entry::Slots, 4.0);
        assert_last(&engine, Some(4.0));
    }
}

#[test]
fn a_resume_clears_the_last_time_only_when_it_applies_edits() {
    for mode in MODES {
        let mut engine = loaded(mode);
        run(&mut engine, Entry::Slots, 5.0);
        engine.halt().unwrap();
        let _ = engine.resume().unwrap();
        assert_last(&engine, Some(5.0));
        engine.halt().unwrap();
        engine.set_param(GAIN, Value::Real(3.0)).unwrap();
        assert_last(&engine, Some(5.0));
        let _ = engine.resume().unwrap();
        assert_last(&engine, None);
        // An edit to the value the parameter already has is an edit.
        run(&mut engine, Entry::Slots, 6.0);
        engine.halt().unwrap();
        engine.set_param(GAIN, Value::Real(3.0)).unwrap();
        let _ = engine.resume().unwrap();
        assert_last(&engine, None);
    }
}

#[test]
fn the_engines_of_a_run_seed_start_without_a_last_time() {
    for mode in MODES {
        let seed = loaded(mode)
            .into_run_seed()
            .map_err(|(_, error)| error)
            .unwrap();
        let mut first = seed.fresh_engine().unwrap();
        run(&mut first, Entry::Named, 5.0);
        assert_last(&first, Some(5.0));
        assert_last(&seed.fresh_engine().unwrap(), None);
    }
}
