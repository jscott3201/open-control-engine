//! The classes that integrate a held input (issue #1212) in checked and in reference execution:
//! where a non-finite input is refused, what a refused frame leaves of the pending interval, how
//! a host leaves an interval that overflows, and words restored between two frames.
//!
//! `docs/design/block-wise-hold.md` §1 states the rules. The held `u` of `TimerAccumulating` is a
//! Boolean, so only the other two classes can be given a non-finite one. The classes whose
//! response is a decay (issue #1213) are in `decay_classes`, the controllers (issue #1214) in
//! `pid_classes`.

use core::cell::Cell;

use oce_blocks::numeric::{Fault, NonFinite, Probe, Site};

use super::checked_frames::{blob, same_frame};
use super::*;
use crate::blob::{CheckedExecutable, CheckedStateWordsError, Executable, StateWordsRefusal};
use crate::frame::{
    CheckedFrameError, FrameRefusal, NonFiniteInputPolicy, NumericFault, NumericKind,
    NumericOrigin, NumericPass, NumericSite,
};
use crate::tick::{EvaluationFault, Pass, eval_with_probe};
use Value::{Boolean, Real};

mod decay_classes;
mod pid_classes;

const INTEGRATOR: &str = "CDL.Reals.IntegratorWithReset";
const AVERAGE: &str = "CDL.Reals.MovingAverage";
const TIMER: &str = "CDL.Logical.TimerAccumulating";

const NON_FINITE: [(f64, NumericKind, NonFinite); 3] = [
    (f64::NAN, NumericKind::Nan, NonFinite::Nan),
    (
        f64::INFINITY,
        NumericKind::PositiveInfinity,
        NonFinite::PositiveInfinity,
    ),
    (
        f64::NEG_INFINITY,
        NumericKind::NegativeInfinity,
        NonFinite::NegativeInfinity,
    ),
];

/// One block of each of the three classes, each input on its own slot.
fn one_of_each() -> Vec<u8> {
    blob(&[
        (INTEGRATOR, &[("k", Real(3.0)), ("y_start", Real(-0.0))]),
        (AVERAGE, &[("delta", Real(1.5))]),
        (TIMER, &[("t", Real(1.0))]),
    ])
}

/// The slots of [`one_of_each`]: the integrator's `u`, `y_reset_in` and `trigger`, the average's
/// `u`, and the timer's `u` and `reset`.
fn inputs(integrated: f64, averaged: f64, on: bool, reset: bool) -> [Value; 6] {
    [
        Real(integrated),
        Real(5.0),
        Boolean(reset),
        Real(averaged),
        Boolean(on),
        Boolean(reset),
    ]
}

/// The state words of block `index`.
fn region<'a>(executable: &'a Executable<'_>, index: usize) -> &'a [u64] {
    let state = &executable.decoded().state;
    let slot = state.slots[state.slot_of[index]];
    &state.words[slot.offset..slot.offset + slot.len]
}

/// The first output of block `index`.
fn output(executable: &Executable<'_>, index: usize) -> f64 {
    let decoded = executable.decoded();
    let port = decoded.model.blocks[index].outputs[0];
    match decoded.state.values[port.0 as usize] {
        Real(y) => y,
        ref other => panic!("expected a Real output, got {other:?}"),
    }
}

#[test]
fn a_non_finite_input_is_refused_at_the_frame_that_supplies_it_and_nothing_is_held() {
    let bytes = one_of_each();
    for (value, kind, _) in NON_FINITE {
        for (slot, bad) in [
            (0, inputs(value, 4.0, true, false)),
            (3, inputs(2.0, value, true, false)),
        ] {
            // At the input gate, and at the check behind it when the host opens the gate.
            let gate = CheckedFrameError::Admission {
                source: FrameRefusal::InputNonFinite { slot },
            };
            let numeric = CheckedFrameError::Numeric {
                source: NumericFault {
                    kind,
                    origin: NumericOrigin::BoundaryInput { slot },
                },
            };
            // At the first frame, inside an interval, and at a repeated time.
            let frames = [(0, 0.0), (1, 1.0), (1, 0.0)];
            let policies = [
                (NonFiniteInputPolicy::Refuse, &gate),
                (NonFiniteInputPolicy::Admit, &numeric),
            ];
            for ((accepted, time), (policy, refusal)) in frames
                .iter()
                .flat_map(|frame| policies.iter().map(move |policy| (*frame, *policy)))
            {
                let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
                let mut reference = Executable::from_blob(&bytes).unwrap();
                let good = inputs(2.0, 4.0, true, false);
                for _ in 0..accepted {
                    checked.execute_frame(0.0, &good, &NoopDiagnostics).unwrap();
                    reference
                        .execute_frame(0.0, &good, &NoopDiagnostics)
                        .unwrap();
                }
                checked.set_non_finite_input_policy(policy);
                assert_eq!(
                    checked.execute_frame(time, &bad, &NoopDiagnostics).as_ref(),
                    Err(refusal)
                );
                same_frame(&checked.live, &reference);
                // The interval that was pending goes on, with the input the last accepted frame
                // gave.
                for t in [1.5, 2.0] {
                    checked.execute_frame(t, &good, &NoopDiagnostics).unwrap();
                    reference.execute_frame(t, &good, &NoopDiagnostics).unwrap();
                    same_frame(&checked.live, &reference);
                }
            }
        }
    }
}

/// The driver refuses a non-finite boundary input before the frame, and the emit pass refuses
/// one that a block computed. The commit's own probe stands behind both, so it is reached here by
/// setting the connector: it names the held word.
#[test]
fn the_commit_refuses_a_non_finite_input_and_names_the_word_that_would_hold_it() {
    for (class, held) in [(INTEGRATOR, 2), (AVERAGE, 5)] {
        for (value, _, kind) in NON_FINITE {
            let mut b = ModelBuilder::default();
            let (id, u, _) = b.block_real(make(class, &[]));
            let schedule = compile(&b.model, &b.blocks).unwrap();
            let mut state = allocate_state(&b.model, &b.blocks).unwrap();
            let mut clock = Clock::default();
            let mut frame = |state: &mut RunState, t: f64| {
                let frame = clock.frame(t);
                let cell = Cell::new(None);
                eval_with_probe(
                    &mut EvalContext {
                        model: &b.model,
                        schedule: &schedule,
                        blocks: &b.blocks,
                        diagnostics: &NoopDiagnostics,
                        state,
                        initial: frame.initial,
                        step: frame.step,
                        skipped: 0.0,
                    },
                    frame.t,
                    Probe::recording(&cell),
                )
            };
            frame(&mut state, 0.0).unwrap();
            state.values[u[0].0 as usize] = Real(value);
            assert_eq!(
                frame(&mut state, 1.0),
                Err(EvaluationFault {
                    block: id,
                    pass: Pass::Commit,
                    fault: Fault::new(Site::State(held), kind),
                }),
                "{class}"
            );
        }
    }
}

#[test]
fn reference_execution_shows_a_non_finite_input_an_interval_later_and_a_reset_clears_it() {
    let bytes = one_of_each();
    for (value, ..) in NON_FINITE {
        let mut reference = Executable::from_blob(&bytes).unwrap();
        reference.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
        let bad = inputs(value, value, true, false);
        reference
            .execute_frame(0.0, &bad, &NoopDiagnostics)
            .unwrap();
        // The frame that supplies it shows the start values.
        assert_eq!(output(&reference, 0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(output(&reference, 1).to_bits(), 0);
        let good = inputs(1.0, 1.0, true, false);
        reference
            .execute_frame(1.0, &good, &NoopDiagnostics)
            .unwrap();
        for block in [0, 1] {
            let (y, held) = (output(&reference, block), region(&reference, block)[0]);
            assert_eq!(y.to_bits(), value.to_bits(), "block {block}");
            assert_eq!(held, value.to_bits(), "block {block}");
        }
        // The integrator recovers at a reset; the average has none and keeps its integral.
        let reset = inputs(1.0, 1.0, true, true);
        reference
            .execute_frame(2.0, &reset, &NoopDiagnostics)
            .unwrap();
        assert_eq!(output(&reference, 0).to_bits(), 5.0f64.to_bits());
        reference
            .execute_frame(3.0, &reset, &NoopDiagnostics)
            .unwrap();
        assert_eq!(output(&reference, 0).to_bits(), 8.0f64.to_bits());
        assert!(!output(&reference, 1).is_finite());
    }
}

/// The largest finite input over 2 s, three times the gain: the integral overflows.
#[test]
fn an_overflowing_interval_is_refused_until_a_repeated_time_or_a_reset_replaces_it() {
    let bytes = one_of_each();
    let big = inputs(f64::MAX, 1.0, true, false);
    let good = inputs(1.0, 1.0, true, false);
    let start = || {
        let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
        checked.execute_frame(0.0, &big, &NoopDiagnostics).unwrap();
        checked
    };
    let refused = Err(CheckedFrameError::Numeric {
        source: NumericFault {
            kind: NumericKind::PositiveInfinity,
            origin: NumericOrigin::Block {
                index: 0,
                class: INTEGRATOR,
                pass: NumericPass::Emit,
                site: NumericSite::Output(0),
            },
        },
    });
    // Every later frame is refused, whatever its inputs, and keeps the state as it was.
    let mut checked = start();
    let words = checked.live.state_words().to_vec();
    for t in [2.0, 3.0, 2.5] {
        assert_eq!(checked.execute_frame(t, &good, &NoopDiagnostics), refused);
        assert_eq!(checked.live.state_words(), words);
    }
    // A frame at the last accepted time ends no interval and replaces the held input.
    checked.execute_frame(0.0, &good, &NoopDiagnostics).unwrap();
    checked.execute_frame(2.0, &good, &NoopDiagnostics).unwrap();
    assert_eq!(output(&checked.live, 0).to_bits(), 6.0f64.to_bits());
    // A reset at the frame discards the interval, so the frame is accepted.
    let mut checked = start();
    let reset = inputs(1.0, 1.0, true, true);
    checked
        .execute_frame(2.0, &reset, &NoopDiagnostics)
        .unwrap();
    assert_eq!(output(&checked.live, 0).to_bits(), 5.0f64.to_bits());
    checked.execute_frame(3.0, &good, &NoopDiagnostics).unwrap();
    assert_eq!(output(&checked.live, 0).to_bits(), 8.0f64.to_bits());
}

/// Words from before the large input was held leave the refusal; words from after it hold it too.
/// Raw words carry no clock, so they go into an executable that stands at the time they were taken.
#[test]
fn an_overflowing_interval_is_left_by_words_from_before_the_large_input() {
    let bytes = one_of_each();
    let good = inputs(1.0, 1.0, true, false);
    let at = |t: f64| {
        let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
        let other = inputs(40.0, 50.0, false, false);
        checked.execute_frame(t, &other, &NoopDiagnostics).unwrap();
        checked
    };
    let overflows = |checked: &mut CheckedExecutable<'_>| {
        let refusal = checked.execute_frame(2.0, &good, &NoopDiagnostics);
        assert!(
            matches!(refusal, Err(CheckedFrameError::Numeric { source: fault })
                if fault.kind == NumericKind::PositiveInfinity),
            "{refusal:?}"
        );
    };
    let mut failed = CheckedExecutable::from_blob(&bytes).unwrap();
    failed.execute_frame(0.0, &good, &NoopDiagnostics).unwrap();
    let before = failed.live.state_words().to_vec();
    let large = inputs(f64::MAX, 1.0, true, false);
    failed.execute_frame(1.0, &large, &NoopDiagnostics).unwrap();
    let after = failed.live.state_words().to_vec();
    overflows(&mut failed);

    // In place the clock stands at 1 s, and the average refuses a history that ends at 0 s.
    assert_eq!(
        failed.restore_state_words(&before),
        Err(CheckedStateWordsError::Structural {
            source: StateWordsRefusal::InvalidRegion { block: 1 }
        })
    );
    overflows(&mut failed);
    let mut resumed = at(1.0);
    resumed.restore_state_words(&after).unwrap();
    overflows(&mut resumed);

    // y = 0 + 3 * 1 * 2, then 6 + 3 * 1 * 2; every block goes on as in a run without the failure.
    let mut whole = Executable::from_blob(&bytes).unwrap();
    whole.execute_frame(0.0, &good, &NoopDiagnostics).unwrap();
    let mut resumed = at(0.0);
    resumed.restore_state_words(&before).unwrap();
    for (t, y) in [(2.0, 6.0_f64), (4.0, 12.0)] {
        whole.execute_frame(t, &good, &NoopDiagnostics).unwrap();
        resumed.execute_frame(t, &good, &NoopDiagnostics).unwrap();
        assert_eq!(output(&resumed.live, 0).to_bits(), y.to_bits());
        same_frame(&resumed.live, &whole);
    }
}

/// The two hazards of raw words that `docs/host-responsibilities.md` names. Without a block that
/// checks its own times, words put back at a later clock are accepted and the time between is lost.
/// In a new executable at the words' own time, the outputs keep the start values until the next frame.
#[test]
fn older_words_lose_time_in_place_and_leave_start_values_in_a_new_executable() {
    let bytes = blob(&[
        (INTEGRATOR, &[("k", Real(3.0)), ("y_start", Real(7.0))]),
        (TIMER, &[("t", Real(1000.0))]),
    ]);
    // The integrator's `u`, `y_reset_in` and `trigger`, then the timer's `u` and `reset`.
    let on = [
        Real(1.0),
        Real(5.0),
        Boolean(false),
        Boolean(true),
        Boolean(false),
    ];
    let outputs = |checked: &CheckedExecutable<'_>| [0, 1].map(|i| output(&checked.live, i));
    let mut run = CheckedExecutable::from_blob(&bytes).unwrap();
    run.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    for t in [0.0, 10.0] {
        run.execute_frame(t, &on, &NoopDiagnostics).unwrap();
    }
    assert_eq!(outputs(&run), [37.0, 10.0], "7 + 3 * 10, and 10 s on");
    let words = run.live.state_words().to_vec();
    run.execute_frame(20.0, &on, &NoopDiagnostics).unwrap();

    // In place: accepted, the clock stays at 20 s, and the 10 s before it count for nothing.
    assert_eq!(run.restore_state_words(&words), Ok(()));
    assert_eq!(run.time(), Some(20.0));
    run.execute_frame(22.0, &on, &NoopDiagnostics).unwrap();
    assert_eq!(outputs(&run), [43.0, 12.0], "37 + 3 * 2, and 10 + 2");

    // Decoded again: the sequence and the policy start again too.
    let mut resumed = CheckedExecutable::from_blob(&bytes).unwrap();
    assert_eq!(resumed.sequence(), 0);
    assert_eq!(
        resumed.non_finite_input_policy(),
        NonFiniteInputPolicy::Refuse
    );
    resumed.execute_frame(10.0, &on, &NoopDiagnostics).unwrap();
    assert_eq!(outputs(&resumed), [7.0, 0.0], "the start values");
    resumed.restore_state_words(&words).unwrap();
    assert_eq!(
        outputs(&resumed),
        [7.0, 0.0],
        "the restore changes no output"
    );
    // The input held at 10 s covers the whole gap.
    resumed.execute_frame(22.0, &on, &NoopDiagnostics).unwrap();
    assert_eq!(outputs(&resumed), [73.0, 22.0], "37 + 3 * 12, and 10 + 12");
}

/// A frame another block refuses keeps nothing: not the integral up to its time, not the inputs
/// it brought. The next frame integrates from the last accepted frame, over the longer step.
#[test]
fn a_refused_frame_holds_none_of_its_inputs() {
    let mut classes = vec![("CDL.Reals.Divide", &[][..])];
    let (gain, window, threshold) = (
        [("k", Real(3.0)), ("y_start", Real(-0.0))],
        [("delta", Real(1.5))],
        [("t", Real(1.0))],
    );
    classes.extend([
        (INTEGRATOR, &gain[..]),
        (AVERAGE, &window[..]),
        (TIMER, &threshold[..]),
    ]);
    let bytes = blob(&classes);
    let with_divisor = |divisor: f64, rest: [Value; 6]| {
        let mut values = vec![Real(1.0), Real(divisor)];
        values.extend(rest);
        values
    };
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let first = with_divisor(1.0, inputs(2.0, 4.0, true, false));
    checked
        .execute_frame(0.0, &first, &NoopDiagnostics)
        .unwrap();
    reference
        .execute_frame(0.0, &first, &NoopDiagnostics)
        .unwrap();
    let refused = with_divisor(0.0, inputs(700.0, 900.0, false, false));
    assert!(matches!(
        checked.execute_frame(1.0, &refused, &NoopDiagnostics),
        Err(CheckedFrameError::Numeric {
            source: NumericFault {
                origin: NumericOrigin::Block { index: 0, .. },
                ..
            }
        })
    ));
    same_frame(&checked.live, &reference);
    let last = with_divisor(1.0, inputs(0.0, 0.0, false, false));
    checked.execute_frame(2.0, &last, &NoopDiagnostics).unwrap();
    reference
        .execute_frame(2.0, &last, &NoopDiagnostics)
        .unwrap();
    same_frame(&checked.live, &reference);
    // 3*2*2 s, the mean 4 of the last 1.5 s, and 2 s accumulated.
    let y = [1, 2, 3].map(|block| output(&checked.live, block));
    assert_eq!(y, [12.0, 4.0, 2.0]);
}

#[test]
fn a_repeated_time_changes_only_the_held_words_in_either_mode() {
    let bytes = one_of_each();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let first = inputs(2.0, 4.0, true, false);
    let second = inputs(-7.0, 9.0, false, false);
    checked
        .execute_frame(0.0, &first, &NoopDiagnostics)
        .unwrap();
    reference
        .execute_frame(0.0, &first, &NoopDiagnostics)
        .unwrap();
    // The integral starts at -0.0, which `x + 0.0` would turn into +0.0.
    assert_eq!(region(&reference, 0)[0], (-0.0f64).to_bits());
    let before: Vec<_> = (0..3)
        .map(|block| region(&reference, block).to_vec())
        .collect();
    for t in [0.0, -0.0] {
        checked.execute_frame(t, &second, &NoopDiagnostics).unwrap();
        reference
            .execute_frame(t, &second, &NoopDiagnostics)
            .unwrap();
        same_frame(&checked.live, &reference);
        let mut want = before.clone();
        want[0][2] = (-7.0f64).to_bits();
        want[1][5] = 9.0f64.to_bits();
        want[2][1] = 0;
        for (block, want) in want.iter().enumerate() {
            assert_eq!(region(&reference, block), want, "block {block} at {t:?}");
        }
    }
}

/// Words taken between two frames, with an interval pending, restored into an executable that has
/// run other frames: the run goes on bit for bit, on steps whose sums round.
#[test]
fn words_restored_in_mid_interval_continue_bit_for_bit() {
    let bytes = one_of_each();
    let script = [
        (0.1, inputs(0.7, -1.1, true, false)),
        (0.4, inputs(0.3, 2.3, true, false)),
        (1.3, inputs(-0.9, 0.2, false, false)),
        (1.3, inputs(1.7, 0.6, true, false)),
        (2.6, inputs(0.4, 0.9, true, true)),
        (3.7, inputs(0.1, 0.8, false, true)),
    ];
    for cut in 1..script.len() {
        let mut whole = Executable::from_blob(&bytes).unwrap();
        for (t, values) in &script[..cut] {
            whole.execute_frame(*t, values, &NoopDiagnostics).unwrap();
        }
        // The other run reaches the same clock with other inputs, so its words differ.
        let mut resumed = CheckedExecutable::from_blob(&bytes).unwrap();
        for (t, _) in &script[..cut] {
            let other = inputs(40.0, 50.0, false, false);
            resumed.execute_frame(*t, &other, &NoopDiagnostics).unwrap();
        }
        assert_ne!(resumed.live.state_words(), whole.state_words());
        resumed.restore_state_words(whole.state_words()).unwrap();
        for (t, values) in &script[cut..] {
            whole.execute_frame(*t, values, &NoopDiagnostics).unwrap();
            resumed.execute_frame(*t, values, &NoopDiagnostics).unwrap();
            same_frame(&resumed.live, &whole);
        }
    }
}
