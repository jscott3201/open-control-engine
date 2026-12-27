//! The declared frame period in a run's state (`docs/design/declared-frame-period.md` §4, §5 and
//! §8): a snapshot and a checkpoint carry it, both restores refuse another one before they compare
//! the programs, every engine of a seed has it, and a run that goes on from saved state is bit for
//! bit the run that never stopped.
//!
//! A window's model is one `MovingAverage` and nothing else, so a snapshot of it holds the input,
//! the output and every word of the window.

use oce_model::{ModelGraph, ParamTable};

use super::common::{Arc, Mb, Value, ValueType, advance, rp};
use super::state_family_tests::model;
use super::state_images::SnapshotImage;
use crate::{
    Engine, EngineOptions, EngineStateError, EngineStateSnapshot, ExecutionMode, FramePeriod,
    OcError, RunSeed, RuntimeWarningCode, StatePortability,
};

const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];
const WINDOW: &str = "CDL.Reals.MovingAverage";
/// Half an hour: 7,214 state words when no period is declared and 136 at a frame a minute.
const DELTA: f64 = 1800.0;
/// The word of a window that counts the history points it holds.
const HELD: usize = 3;
/// The word that latches its warning.
const COALESCED: usize = 4;

fn period(seconds: f64) -> Option<FramePeriod> {
    Some(FramePeriod::from_seconds(seconds).unwrap())
}

fn window(delta: f64) -> ModelGraph {
    let values = vec![rp("delta", delta)];
    model(WINDOW, ParamTable { values })
}

/// A program with a state of its own and no window.
fn windowless(_: f64) -> ModelGraph {
    let values = vec![rp("samplePeriod", 60.0)];
    model("CDL.Discrete.UnitDelay", ParamTable { values })
}

/// A program without a state word: its snapshot and its checkpoint hold the connector values and
/// the clock, and still belong to one period.
fn stateless(_: f64) -> ModelGraph {
    model("CDL.Reals.Abs", ParamTable { values: vec![] })
}

fn load(mode: ExecutionMode, frame_period: Option<FramePeriod>, model: ModelGraph) -> Engine {
    let mut engine = Engine::with_options(EngineOptions {
        execution_mode: mode,
        frame_period,
    });
    engine
        .build_model_in_memory(model, Some("urn:test:frame-period"))
        .unwrap();
    engine
}

fn bytes(engine: &Engine) -> Vec<u8> {
    engine.state_snapshot().unwrap().into_bytes()
}

/// Run a frame at `t` with an input that is another number at every time, and return the number of
/// warnings.
fn frame(engine: &mut Engine, t: f64) -> usize {
    let input = engine.input_definitions().unwrap()[0].path.clone();
    let u = 20.0 + 7.0 * (t / 97.0).sin();
    let frame = advance(engine, t, &[(input.as_str(), Value::Real(u))]).unwrap();
    for warning in frame.diagnostics() {
        assert_eq!(warning.code, RuntimeWarningCode::MovingAverageCoalesced);
    }
    frame.diagnostics().len()
}

/// Run both engines through the same frames and compare everything a snapshot holds after each.
fn assert_in_step(context: &str, ours: &mut Engine, theirs: &mut Engine, times: &[f64]) {
    for &t in times {
        assert_eq!(frame(ours, t), frame(theirs, t), "{context} {t}");
        assert_eq!(bytes(ours), bytes(theirs), "{context} {t}");
    }
}

fn mismatch(result: Result<(), OcError>) -> (Option<FramePeriod>, Option<FramePeriod>) {
    match result {
        Err(OcError::State {
            source: EngineStateError::FramePeriodMismatch { snapshot, target },
        }) => (snapshot, target),
        other => panic!("expected FramePeriodMismatch, got {other:?}"),
    }
}

#[test]
fn both_restores_refuse_another_period_in_every_direction_and_leave_the_engine_as_it_was() {
    let sixty = 60.0f64;
    // Periods of rings of other sizes, of one size (every period from an hour on gives a window of
    // half an hour the fewest slots there are) and none at all.
    let periods = [
        None,
        period(sixty),
        period(f64::from_bits(sixty.to_bits() + 1)),
        period(3600.0),
        period(7200.0),
    ];
    for mode in MODES {
        for (name, program) in [
            ("a window", window as fn(f64) -> ModelGraph),
            ("no window", windowless),
            ("no state word", stateless),
        ] {
            for source_period in periods {
                let mut source = load(mode, source_period, program(DELTA));
                (1..4).for_each(|k| {
                    frame(&mut source, 60.0 * f64::from(k));
                });
                let snapshot = source.state_snapshot().unwrap();
                let checkpoint = source.checkpoint().unwrap();
                assert_eq!(checkpoint.words.is_empty(), name == "no state word");
                for target_period in periods {
                    let context = format!("{name}: {source_period:?} into {target_period:?}");
                    // A target of the snapshot may not have run a frame, one of a checkpoint may.
                    let mut fresh = load(mode, target_period, program(DELTA));
                    let mut running = load(mode, target_period, program(DELTA));
                    frame(&mut running, 1.0);
                    let before = [bytes(&fresh), bytes(&running)];
                    let results = [
                        fresh.restore_state(&snapshot),
                        running.restore_checkpoint(&checkpoint),
                    ];
                    for ((result, target), before) in
                        results.into_iter().zip([&fresh, &running]).zip(before)
                    {
                        if source_period == target_period {
                            result.unwrap();
                            assert_eq!(bytes(target), snapshot.as_bytes(), "{context}");
                        } else {
                            assert_eq!(
                                mismatch(result),
                                (source_period, target_period),
                                "{context}"
                            );
                            assert_eq!(bytes(target), before, "{context}");
                        }
                    }
                    if source_period != target_period {
                        // The refusal took nothing from the target: it still takes its own state.
                        let mut own = load(mode, target_period, program(DELTA));
                        frame(&mut own, 5.0);
                        fresh.restore_state(&own.state_snapshot().unwrap()).unwrap();
                        assert_in_step(&context, &mut fresh, &mut own, &[60.0, 61.0]);
                    }
                }
            }
        }
    }
}

#[test]
fn the_refusal_prints_both_periods_or_that_none_was_declared() {
    let error =
        |snapshot, target| EngineStateError::FramePeriodMismatch { snapshot, target }.to_string();
    assert_eq!(
        error(period(60.0), None),
        "frame periods differ: the state's is 60.0 s, the target engine's is not declared"
    );
    assert_eq!(
        error(None, period(0.1)),
        "frame periods differ: the state's is not declared, the target engine's is 0.1 s"
    );
    // One unit in the last place apart, and still two numbers.
    let next = f64::from_bits(60.0f64.to_bits() + 1);
    assert_eq!(
        error(period(next), period(60.0)),
        "frame periods differ: the state's is 60.00000000000001 s, the target engine's is 60.0 s"
    );
}

/// Every snapshot below is of another program and declares another period as well.
#[test]
fn the_period_is_compared_after_the_platform_and_the_abi_and_before_the_program() {
    for mode in MODES {
        let source = load(mode, period(60.0), window(DELTA));
        let mut target = load(mode, period(30.0), window(900.0));
        let snapshot = source.state_snapshot().unwrap();
        assert_ne!(
            snapshot.program_identity(),
            target.state_snapshot().unwrap().program_identity()
        );
        let periods = (period(60.0), period(30.0));
        assert_eq!(mismatch(target.restore_state(&snapshot)), periods);
        let checkpoint = source.checkpoint().unwrap();
        assert_eq!(mismatch(target.restore_checkpoint(&checkpoint)), periods);
        // With the target's period the program refuses.
        let same_period = load(mode, period(30.0), window(DELTA));
        assert!(matches!(
            target.restore_state(&same_period.state_snapshot().unwrap()),
            Err(OcError::State {
                source: EngineStateError::ProgramMismatch { .. }
            })
        ));
        assert!(matches!(
            target.restore_checkpoint(&same_period.checkpoint().unwrap()),
            Err(OcError::State {
                source: EngineStateError::ProgramMismatch { .. }
            })
        ));

        let mut image = SnapshotImage::of(&snapshot);
        image.execution_revision += 1;
        assert!(matches!(
            target.restore_state(&image.decode().unwrap()),
            Err(OcError::State { source: EngineStateError::IncompatibleExecution { subject, .. } })
                if subject == "execution-state ABI revision"
        ));
        image.placement = StatePortability::TargetBound {
            arch: "another".into(),
            os: "platform".into(),
        };
        assert!(matches!(
            target.restore_state(&image.decode().unwrap()),
            Err(OcError::State {
                source: EngineStateError::TargetDomainMismatch { .. }
            })
        ));
    }
}

#[test]
fn a_period_moves_eight_bytes_of_a_snapshot_without_a_window_and_none_of_its_identity() {
    for mode in MODES {
        let undeclared = load(mode, None, windowless(DELTA))
            .state_snapshot()
            .unwrap();
        for seconds in [f64::from_bits(1), 0.1, 60.0, f64::MAX] {
            let declared = load(mode, period(seconds), windowless(DELTA));
            assert_eq!(declared.declared_frame_period(), period(seconds));
            let declared = declared.state_snapshot().unwrap();
            assert_eq!(declared.program_identity(), undeclared.program_identity());
            let mut image = SnapshotImage::of(&undeclared);
            assert_eq!(image.period, 0);
            image.period = seconds.to_bits();
            assert_eq!(image.encode(), declared.as_bytes(), "{seconds}");
        }
    }
}

/// Every child of a seed has the period, and the layout of an engine that loaded the program
/// alone. A changed `delta` gives a ring for the new window and the same period.
#[test]
fn a_seeds_children_and_a_resume_with_another_window_keep_the_period() {
    const DELTA_PATH: &str = "urn:test:CDL.Reals.MovingAverage:block.delta";
    let tuned = |engine: &mut Engine, delta: f64| {
        engine.halt().unwrap();
        engine.set_param(DELTA_PATH, Value::Real(delta)).unwrap();
        let _ = engine.resume().unwrap();
    };
    for mode in MODES {
        for declared in [None, period(60.0)] {
            let alone = |delta| load(mode, declared, window(delta));
            let seed: RunSeed = alone(DELTA)
                .into_run_seed()
                .unwrap_or_else(|(_, error)| panic!("{error}"));
            let mut first = seed.fresh_engine().unwrap();
            let mut second = seed.fresh_engine().unwrap();
            for child in [&first, &second] {
                assert_eq!(child.declared_frame_period(), declared);
                assert_eq!(bytes(child), bytes(&alone(DELTA)));
            }
            // The two edits a host makes: before a first frame, and in the middle of a run.
            tuned(&mut first, 600.0);
            frame(&mut second, 60.0);
            frame(&mut second, 120.0);
            for delta in [600.0, 7200.0, DELTA] {
                tuned(&mut second, delta);
                assert_eq!(second.declared_frame_period(), declared);
                assert_eq!(bytes(&second), bytes(&alone(delta)), "{delta}");
            }
            assert_eq!(bytes(&first), bytes(&alone(600.0)));
            let words = first.state.words.len();
            assert_eq!(words, if declared.is_some() { 56 } else { 4_110 });
            // The edited child takes the state of a loaded engine of the edited program, and refuses
            // it for another period. Its record is its own, so the two are compared.
            let mut source = alone(600.0);
            frame(&mut source, 60.0);
            let other = load(mode, period(61.0), window(600.0)).checkpoint();
            let refused = first.restore_checkpoint(&other.unwrap());
            assert_eq!(mismatch(refused), (period(61.0), declared));
            let checkpoint = source.checkpoint().unwrap();
            first.restore_checkpoint(&checkpoint).unwrap();
            assert_in_step("edited", &mut first, &mut source, &[120.0, 121.0, 122.0]);
        }
    }
}

/// A run saved in the middle of its window goes on bit for bit, from a snapshot, from a checkpoint
/// and from a snapshot that a checkpoint wrote after its engine was gone.
#[test]
fn a_run_restored_in_mid_window_continues_bit_for_bit() {
    let time = |k: u32| 60.0 * f64::from(k);
    for mode in MODES {
        for saved_after in [1, 3, 17, 31, 64] {
            let mut run = load(mode, period(60.0), window(DELTA));
            (0..saved_after).for_each(|k| assert_eq!(frame(&mut run, time(k)), 0));
            let snapshot = run.state_snapshot().unwrap();
            let checkpoint = run.checkpoint().unwrap();
            let mut rewound = load(mode, period(60.0), window(DELTA));
            rewound.restore_checkpoint(&checkpoint).unwrap();
            let later: Vec<u8> = {
                let mut stopped = load(mode, period(60.0), window(DELTA));
                stopped.restore_checkpoint(&checkpoint).unwrap();
                let kept = stopped.checkpoint().unwrap();
                drop(stopped);
                kept.to_snapshot().unwrap().into_bytes()
            };
            assert_eq!(later, snapshot.as_bytes(), "{saved_after}");
            let mut restarted = load(mode, period(60.0), window(DELTA));
            restarted
                .restore_state(&EngineStateSnapshot::from_bytes(&later).unwrap())
                .unwrap();
            for k in saved_after..saved_after + 70 {
                assert_eq!(frame(&mut run, time(k)), 0);
                for restored in [&mut rewound, &mut restarted] {
                    assert_eq!(frame(restored, time(k)), 0);
                    assert_eq!(bytes(restored), bytes(&run), "{saved_after}, {k}");
                }
            }
            // The target of another period refuses what the checkpoint wrote.
            let mut other = load(mode, None, window(DELTA));
            let later = EngineStateSnapshot::from_bytes(&later).unwrap();
            assert_eq!(mismatch(other.restore_state(&later)), (period(60.0), None));
        }
    }
}

/// A run whose window has reported that it joins history is saved and restored, and joins again.
/// The latch travels with the state, so the restored runs do not report it a second time.
#[test]
fn a_restored_run_that_has_warned_merges_again_and_does_not_warn_again() {
    for mode in MODES {
        // Frames three times as often as declared.
        let mut run = load(mode, period(60.0), window(DELTA));
        let warned: Vec<u32> = (0..40)
            .filter(|&k| frame(&mut run, 20.0 * f64::from(k)) == 1)
            .collect();
        assert_eq!(warned, [2], "the first frame that has two before it");
        assert_eq!(run.state.words[COALESCED], 1);

        let mut from_snapshot = load(mode, period(60.0), window(DELTA));
        from_snapshot
            .restore_state(&run.state_snapshot().unwrap())
            .unwrap();
        let mut from_checkpoint = load(mode, period(60.0), window(DELTA));
        from_checkpoint
            .restore_checkpoint(&run.checkpoint().unwrap())
            .unwrap();
        let held = |engine: &Engine| engine.state.words[HELD];
        let mut merged = 0;
        for k in 40..400 {
            let before = held(&run);
            assert_eq!(frame(&mut run, 20.0 * f64::from(k)), 0);
            merged += u32::from(held(&run) <= before);
            for restored in [&mut from_snapshot, &mut from_checkpoint] {
                assert_eq!(frame(restored, 20.0 * f64::from(k)), 0, "{k}");
                assert_eq!(bytes(restored), bytes(&run), "{k}");
            }
        }
        assert!(merged > 100, "the runs went on joining history: {merged}");

        // Without the latch in the state, the restored run would have reported it again.
        let mut image = SnapshotImage::of(&run.state_snapshot().unwrap());
        image.words[COALESCED] = 0;
        let mut forgetful = load(mode, period(60.0), window(DELTA));
        forgetful.restore_state(&image.decode().unwrap()).unwrap();
        let again: usize = (400..410)
            .map(|k| frame(&mut forgetful, 20.0 * f64::from(k)))
            .sum();
        assert_eq!(again, 1);
    }
}

/// A smaller ring counts less against the state budget, so a program of many long windows can load
/// for a declared period and be refused without one. A resume that asks for more than the budget
/// is refused and leaves the engine halted, with a period as without one.
#[test]
fn many_long_windows_load_for_a_declared_period_and_pass_the_state_budget_without_one() {
    const WINDOWS: usize = 17;
    let day = || {
        let mut model = Mb::new();
        for _ in 0..WINDOWS {
            let real = [ValueType::Real];
            model.block(WINDOW, &real, &real, vec![rp("delta", 86_400.0)]);
        }
        let mut model = model.finish();
        model.external_inputs = model.blocks.iter().map(|block| block.inputs[0]).collect();
        model
    };
    let exceeded = |error: &OcError| {
        matches!(
            error,
            OcError::Build {
                source: oce_graph::BuildError::StateTooLarge { .. }
            }
        )
    };
    for mode in MODES {
        let error = Engine::with_execution_mode(mode)
            .build_model_in_memory(day(), None)
            .unwrap_err();
        assert!(exceeded(&error), "{error:?}");

        let mut declared = load(mode, period(60.0), day());
        // One more slot than two for each minute of the day, and four spare ones.
        assert_eq!(declared.state.words.len(), WINDOWS * (6 + 2 * (2_881 + 4)));
        declared.halt().unwrap();
        for block in 0..WINDOWS {
            // A year of minutes fills the largest ring there is.
            let path = format!("b{block}.delta");
            declared
                .set_param(&path, Value::Real(31_536_000.0))
                .unwrap();
        }
        let error = declared.resume().unwrap_err();
        assert!(exceeded(&error), "{error:?}");
        assert_eq!(declared.mode(), crate::RunMode::Halted);
        assert_eq!(declared.declared_frame_period(), period(60.0));
    }
}

/// A host reuses one checkpoint for engines of one program that declare different periods. Their
/// identities are equal and so are the lengths of their states, so nothing but the period tells
/// the captures apart: each has to replace the record of the one before it.
#[test]
fn a_reused_checkpoint_takes_the_period_of_the_engine_captured_last() {
    // A window of 3 s has the fewest slots there are at both periods.
    let programs = [
        ("a window", window(3.0)),
        ("no window", windowless(DELTA)),
        ("no state word", stateless(DELTA)),
    ];
    let periods = [period(1.0), period(2.0), None];
    for mode in MODES {
        for (name, program) in &programs {
            for (first, second) in [(0, 1), (1, 0), (0, 2), (2, 0)] {
                // Without a period a window has another size, and then another identity.
                if *name == "a window" && (first == 2 || second == 2) {
                    continue;
                }
                let [first, second] = [periods[first], periods[second]];
                let context = format!("{mode:?} {name}: {first:?}, then {second:?}");
                let mut one = load(mode, first, program.clone());
                let mut other = load(mode, second, program.clone());
                frame(&mut one, 2.0);
                frame(&mut other, 4.0);
                let snapshots = [&one, &other].map(|engine| engine.state_snapshot().unwrap());
                assert_eq!(
                    snapshots[0].program_identity(),
                    snapshots[1].program_identity(),
                    "{context}"
                );

                let mut checkpoint = one.checkpoint().unwrap();
                other.checkpoint_into(&mut checkpoint).unwrap();
                let captured = checkpoint.to_snapshot().unwrap();
                assert!(captured.as_bytes() == snapshots[1].as_bytes(), "{context}");
                let refused = mismatch(one.restore_checkpoint(&checkpoint));
                assert_eq!(refused, (second, first), "{context}");
                assert!(bytes(&one) == snapshots[0].as_bytes(), "{context}");
                let mut fresh = load(mode, second, program.clone());
                for target in [&mut other, &mut fresh] {
                    target.restore_checkpoint(&checkpoint).unwrap();
                    assert!(bytes(target) == snapshots[1].as_bytes(), "{context}");
                }
            }
        }
    }
}

/// One record serves the checkpoints of a run, so a checkpoint names its period with no engine.
#[test]
fn a_checkpoint_shares_the_record_that_holds_the_period() {
    let engine = load(ExecutionMode::Checked, period(0.5), window(DELTA));
    let checkpoint = engine.checkpoint().unwrap();
    assert!(Arc::ptr_eq(&checkpoint.program, engine.program().unwrap()));
    assert_eq!(checkpoint.program.frame_period, period(0.5));
}
