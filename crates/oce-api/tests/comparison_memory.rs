//! From which hysteresis `h` on the four comparison blocks remember their output (issue #1429).
//!
//! `Greater.mo`, `GreaterThreshold.mo`, `Less.mo` and `LessThreshold.mo` have the parameter
//! `have_hysteresis=h >= 1E-10`. Only where it is true does the source have the inner block with
//! `pre(y)`; otherwise `y` is the plain comparison. Before, the engine remembered for any positive
//! `h`, and an output stayed on when the input returned to the limit.
//!
//! | `h` | The output for an input on the limit, after one that turned it on |
//! | --- | --- |
//! | 0, or positive and below `1e-10` | off |
//! | `1e-10` and above | on |
//!
//! **After a change of `h` across `1e-10`** the block starts again, as every block does at
//! [`Engine::resume`]: what the output was before the change does not count. The source has no
//! other way either, since `h` is a parameter: a new `h` is a new simulation, which begins with its
//! `initial equation`, `pre(y)=pre_y_start`. With an `h` below `1e-10` it has no `pre(y)`, and
//! `pre_y_start` does nothing.
//!
//! **The state layout did not move.** A block with a positive `h` below `1e-10` keeps the state
//! word that it had, with its last output, and does not read it (`oce-blocks`'
//! `reals_comparators_tests.rs`). So a compiled program has the same bytes as before, and a
//! snapshot the same layout.
//!
//! `Comparison::source` in `comparison_hysteresis.rs` is a second writing of the equations of the
//! sources. The tables here are worked out by hand from the same lines.

use crate::comparison_hysteresis::{COMPARISONS, Comparison, H, LIMIT};
use crate::parameter_documents::{Values, param};

use oce_api::{Engine, EngineStateError, ExecutionMode, NonFiniteInputPolicy, OcError, Value};
use oce_graph::blob::Executable;

const MODES: [ExecutionMode; 2] = [ExecutionMode::Checked, ExecutionMode::Reference];

/// The limit of the sources, as a double: `1E-10` in them is the same one.
const SMALLEST: f64 = 1e-10;

/// Without memory: 0, the smallest positive double, the value of the issue and the last double
/// below the limit.
const WITHOUT: [f64; 4] = [0.0, 5e-324, 5e-11, SMALLEST.next_down()];
/// With memory: the limit, the next double and a value of the usual size.
const WITH: [f64; 3] = [SMALLEST, SMALLEST.next_up(), 0.5];

/// The input turns the output on, returns to the limit twice, turns it on again, goes half of
/// `1e-10` past the limit, and leaves every band.
const RETURNS: [f64; 6] = [6.0, LIMIT, LIMIT, 6.0, LIMIT - 5e-11, 3.0];
/// What the sources give for [`RETURNS`], for a start with the output off or on.
const FORGOTTEN: [bool; 6] = [true, false, false, true, false, false];
const REMEMBERED: [bool; 6] = [true, true, true, true, true, false];

fn booleans<const N: usize>(values: [bool; N]) -> [Value; N] {
    values.map(Value::Boolean)
}

fn engine(mode: ExecutionMode, comparison: Comparison, h: f64, pre_y_start: bool) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let document = comparison.file_from(h, pre_y_start);
    let (report, _) = engine.load_cxf(document.as_bytes()).expect("loads");
    assert_eq!(report.warnings, []);
    engine
}

/// Make `h` the hysteresis of a running engine, as a host does.
fn change(engine: &mut Engine, h: f64) {
    engine.halt().expect("halts");
    let report = engine.set_params(&[(H, Value::Real(h))]).expect("accepted");
    assert_eq!(report.findings, []);
    assert_eq!(engine.resume().expect("resumes").warnings, []);
    assert!(param(engine, "h").bit_eq(&Value::Real(h)));
}

/// Every pair of a value before and a value now, near the limit, near the end of the band of `h`
/// and near that of the smallest band.
fn pairs_near_the_edges(h: f64) -> Vec<f64> {
    let edges = [0.0, h, 5e-11, SMALLEST].map(|gap| [LIMIT - gap, LIMIT + gap]);
    let near: Vec<f64> = edges
        .iter()
        .flatten()
        .flat_map(|edge| [edge.next_down(), *edge, edge.next_up()])
        .chain([-100.0, 0.0, 100.0])
        .collect();
    let pair = |before: &f64| near.iter().flat_map(|now| [*before, *now]).collect();
    near.iter()
        .flat_map(|before| -> Vec<f64> { pair(before) })
        .collect()
}

/// A run with `h` that starts with the output at `pre_y_start`, from the tables above.
fn of_the_table(h: f64) -> [Value; 6] {
    booleans(if WITH.contains(&h) {
        REMEMBERED
    } else {
        FORGOTTEN
    })
}

#[test]
fn an_output_is_remembered_from_the_limit_of_the_source_on() {
    for mode in MODES {
        for comparison in COMPARISONS {
            let inputs = comparison.inputs(&RETURNS);
            for h in WITHOUT.into_iter().chain(WITH) {
                for pre_y_start in [false, true] {
                    let mut engine = engine(mode, comparison, h, pre_y_start);
                    let ran = comparison.run(&mut engine, &inputs);
                    assert_eq!(ran, of_the_table(h), "{mode:?} {}: {h:e}", comparison.class);
                    // The second writing of the equations agrees with the table.
                    assert_eq!(ran, comparison.source(h, pre_y_start, &inputs)[..]);
                }
            }
        }
    }
}

#[test]
fn every_pair_of_inputs_near_the_edges_gives_the_output_of_the_source() {
    for mode in MODES {
        for comparison in COMPARISONS {
            for h in WITHOUT.into_iter().chain(WITH) {
                let inputs = pairs_near_the_edges(h);
                for pre_y_start in [false, true] {
                    let mut engine = engine(mode, comparison, h, pre_y_start);
                    let ran = comparison.run(&mut engine, &inputs);
                    let of_the_source = comparison.source(h, pre_y_start, &inputs);
                    assert_eq!(
                        ran,
                        of_the_source[..],
                        "{mode:?} {}: {h:e}",
                        comparison.class
                    );
                }
            }
        }
    }
}

/// The output that a block starts from shows on the limit and only with memory.
#[test]
fn the_start_value_counts_only_with_memory() {
    for mode in MODES {
        for comparison in COMPARISONS {
            for pre_y_start in [false, true] {
                let first = |h| {
                    let mut engine = engine(mode, comparison, h, pre_y_start);
                    comparison.run(&mut engine, &[LIMIT])
                };
                for h in WITHOUT {
                    assert_eq!(first(h), booleans([false]), "{}: {h:e}", comparison.class);
                }
                for h in WITH {
                    assert_eq!(
                        first(h),
                        booleans([pre_y_start]),
                        "{}: {h:e}",
                        comparison.class
                    );
                }
            }
        }
    }
}

/// A change across the limit, both ways, while the output is on. The engine then runs as one that
/// was loaded with the new `h`: the output before the change is gone.
#[test]
fn a_change_across_the_limit_starts_the_block_again_with_the_new_rule() {
    let across = WITHOUT.into_iter().flat_map(|below| {
        WITH.into_iter()
            .flat_map(move |from| [(below, from), (from, below)])
    });
    for (before, after) in across {
        for mode in MODES {
            for (comparison, pre_y_start) in COMPARISONS
                .into_iter()
                .flat_map(|each| [(each, false), (each, true)])
            {
                let name = format!("{mode:?} {}: {before:e} to {after:e}", comparison.class);
                let mut changed = engine(mode, comparison, before, pre_y_start);
                let on = comparison.run(&mut changed, &comparison.inputs(&[6.0]));
                assert_eq!(on, booleans([true]), "{name}: on when it is changed");
                change(&mut changed, after);

                // On the limit the first output is the start value with memory, and off without.
                let inputs = comparison.inputs(&[LIMIT, 6.0, LIMIT, 3.0]);
                let ran = comparison.run(&mut changed, &inputs);
                let remembers = WITH.contains(&after);
                let expected = [remembers && pre_y_start, true, remembers, false];
                assert_eq!(ran, booleans(expected), "{name}");
                assert_eq!(ran, comparison.source(after, pre_y_start, &inputs)[..]);
                let mut fresh = engine(mode, comparison, after, pre_y_start);
                assert_eq!(
                    ran,
                    comparison.run(&mut fresh, &inputs),
                    "{name}: as a load"
                );
                assert_eq!(
                    changed.state_snapshot().expect("captures").as_bytes(),
                    fresh.state_snapshot().expect("captures").as_bytes(),
                    "{name}: the state of a load"
                );
            }
        }
    }
}

/// A snapshot that is taken while the output is on continues as the run that it was taken from, on
/// either side of the limit. Its word says that the output was on; without memory the next frame
/// does not ask.
#[test]
fn a_restored_snapshot_continues_with_the_rule_of_its_hysteresis() {
    for mode in MODES {
        for comparison in COMPARISONS {
            for h in WITHOUT.into_iter().chain(WITH) {
                let mut source = engine(mode, comparison, h, false);
                let on = comparison.run(&mut source, &comparison.inputs(&[6.0]));
                assert_eq!(on, booleans([true]));
                let snapshot = source.state_snapshot().expect("captures");
                let checkpoint = source.checkpoint().expect("captures");

                let rest = comparison.inputs(&[LIMIT, LIMIT, 6.0, 3.0]);
                let on_the_limit = WITH.contains(&h);
                let expected = booleans([on_the_limit, on_the_limit, true, false]);
                let continued =
                    |engine: &mut Engine| -> Values { comparison.run_from(engine, 1, &rest) };
                assert_eq!(
                    continued(&mut source),
                    expected,
                    "{}: {h:e}",
                    comparison.class
                );

                let mut other = engine(mode, comparison, h, false);
                other.restore_state(&snapshot).expect("restores");
                assert_eq!(continued(&mut other), expected, "a snapshot of {h:e}");
                source.restore_checkpoint(&checkpoint).expect("restores");
                assert_eq!(continued(&mut source), expected, "a checkpoint of {h:e}");
            }
        }
    }
}

/// `h` is part of the program, so a snapshot does not cross the limit: a host that changes `h`
/// cannot bring the old output back with one.
#[test]
fn a_snapshot_of_the_other_side_of_the_limit_is_refused() {
    let (below, from) = (SMALLEST.next_down(), SMALLEST);
    for comparison in COMPARISONS {
        for (taken, held) in [(below, from), (from, below)] {
            let mut source = engine(ExecutionMode::Checked, comparison, taken, false);
            comparison.run(&mut source, &comparison.inputs(&[6.0]));
            let snapshot = source.state_snapshot().expect("captures");
            let mut target = engine(ExecutionMode::Checked, comparison, held, false);
            let refused = target.restore_state(&snapshot);
            let Err(OcError::State { source: cause, .. }) = refused else {
                panic!("{}: {taken:e} into {held:e}: {refused:?}", comparison.class);
            };
            assert!(
                matches!(cause, EngineStateError::ProgramMismatch { .. }),
                "{cause:?}"
            );
            let ran = comparison.run(&mut target, &comparison.inputs(&RETURNS));
            assert_eq!(ran, of_the_table(held), "the refused engine is as it was");
        }
    }
}

/// Inputs that are not finite, which only Reference execution lets into a block.
#[test]
fn an_input_that_is_not_finite_gives_the_output_of_the_source() {
    let above = [
        6.0,
        f64::NAN,
        LIMIT,
        f64::INFINITY,
        LIMIT,
        f64::NEG_INFINITY,
        6.0,
        LIMIT,
    ];
    for comparison in COMPARISONS {
        // `Comparison::inputs` mirrors an infinity to the other one.
        let inputs = comparison.inputs(&above);
        for h in WITHOUT.into_iter().chain(WITH) {
            let mut engine = engine(ExecutionMode::Reference, comparison, h, false);
            engine.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
            let ran = comparison.run(&mut engine, &inputs);
            let on_the_limit = WITH.contains(&h);
            let expected = [
                true,
                false,
                false,
                true,
                on_the_limit,
                false,
                true,
                on_the_limit,
            ];
            assert_eq!(ran, booleans(expected), "{}: {h:e}", comparison.class);
            assert_eq!(ran, comparison.source(h, false, &inputs)[..]);
        }
    }
}

/// A compiled program follows the same rule on both sides of the limit.
#[test]
fn a_compiled_program_follows_the_rule() {
    for comparison in COMPARISONS {
        let inputs = comparison.inputs(&RETURNS);
        for h in WITHOUT.into_iter().chain(WITH) {
            let name = format!("{}: {h:e}", comparison.class);
            let loaded = engine(ExecutionMode::Checked, comparison, h, false);
            let compiled = loaded.compile_blob().expect("compiles");
            let mut target = Executable::from_blob(&compiled.bytes).expect("decodes");
            let mut ran = Vec::new();
            for (second, &u) in (0_u32..).zip(&inputs) {
                // In the order of the paths: `u`, or `u1` and `u2`.
                let driven = [Value::Real(u), Value::Real(LIMIT)];
                let driven = &driven[..target.inputs().len()];
                target
                    .execute_frame(f64::from(second), driven, &oce_blocks::NoopDiagnostics)
                    .expect("runs");
                ran.push(target.output(0).expect("the output").clone());
            }
            assert_eq!(Values(ran), of_the_table(h), "{name}");
        }
    }
}
