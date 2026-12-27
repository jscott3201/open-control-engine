//! `PID` and `PIDWithReset` in checked and in reference execution (issue #1214): where a
//! non-finite input and an overflowing term are refused, which held errors refuse every later
//! frame and how a host leaves that, and words restored between two frames.
//!
//! Each way out that `docs/host-responsibilities.md` names is replayed here, and so is each that it
//! says does not help.

use oce_blocks::numeric::Expression;

use super::*;

const PID: &str = "CDL.Reals.PID";
const RESET: &str = "CDL.Reals.PIDWithReset";
const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;

fn mode(ordinal: u32) -> (&'static str, Value) {
    let class = oce_model::EnumClassId::SIMPLE_CONTROLLER;
    ("controllerType", Value::Enum { class, ordinal })
}

fn pi() -> (&'static str, Value) {
    mode(2)
}

fn pd() -> (&'static str, Value) {
    mode(3)
}

fn pid() -> (&'static str, Value) {
    mode(4)
}

/// Each mode with state, the last one with a reset, on inputs of their own.
fn one_of_each_mode() -> Vec<u8> {
    blob(&[
        (PID, &[pi()]),
        (PID, &[pd()]),
        (PID, &[pid()]),
        (RESET, &[pid(), ("y_reset", Real(0.25))]),
    ])
}

/// The slots of [`one_of_each_mode`]: a setpoint and a measurement for each, and the trigger.
fn slots(e: [f64; 4], trigger: bool) -> [Value; 9] {
    [
        Real(e[0]),
        Real(0.0),
        Real(e[1]),
        Real(0.0),
        Real(e[2]),
        Real(0.0),
        Real(e[3]),
        Real(0.0),
        Boolean(trigger),
    ]
}

fn all(e: f64) -> [Value; 9] {
    slots([e; 4], false)
}

fn both<const N: usize>(
    checked: &mut CheckedExecutable<'_>,
    reference: &mut Executable<'_>,
    t: f64,
    values: &[Value; N],
) {
    checked.execute_frame(t, values, &NoopDiagnostics).unwrap();
    reference
        .execute_frame(t, values, &NoopDiagnostics)
        .unwrap();
    same_frame(&checked.live, reference);
}

/// One frame of a single `PIDWithReset`: its output, or the refusal.
fn controller_frame(
    checked: &mut CheckedExecutable<'_>,
    t: f64,
    e: f64,
    trigger: bool,
) -> Result<f64, NumericFault> {
    let values = [Real(e), Real(0.0), Boolean(trigger)];
    match checked.execute_frame(t, &values, &NoopDiagnostics) {
        Ok(_) => Ok(output(&checked.live, 0)),
        Err(CheckedFrameError::Numeric { source: fault }) => Err(fault),
        Err(other) => panic!("{other:?}"),
    }
}

/// The refusal of block 0, a `PIDWithReset`, at its emission.
fn refused(expression: Expression, kind: NumericKind) -> Result<f64, NumericFault> {
    Err(NumericFault {
        kind,
        origin: NumericOrigin::Block {
            index: 0,
            class: RESET,
            pass: NumericPass::Emit,
            site: NumericSite::Expression(expression.into()),
        },
    })
}

fn reset_controller(params: &[(&str, Value)]) -> CheckedExecutable<'static> {
    let bytes: &'static [u8] = Box::leak(blob(&[(RESET, params)]).into_boxed_slice());
    CheckedExecutable::from_blob(bytes).unwrap()
}

#[test]
fn a_non_finite_input_is_refused_and_the_state_stays_bit_identical() {
    let bytes = one_of_each_mode();
    for (value, kind, _) in NON_FINITE {
        for slot in 0..8 {
            let mut bad = all(0.4);
            bad[slot] = Real(value);
            let gate = CheckedFrameError::Admission {
                source: FrameRefusal::InputNonFinite { slot },
            };
            let numeric = CheckedFrameError::Numeric {
                source: NumericFault {
                    kind,
                    origin: NumericOrigin::BoundaryInput { slot },
                },
            };
            for (policy, refusal) in [
                (NonFiniteInputPolicy::Refuse, &gate),
                (NonFiniteInputPolicy::Admit, &numeric),
            ] {
                // At the first frame, inside an interval, and at a repeated time.
                for (accepted, time) in [(0, 0.0), (1, 1.0), (1, 0.0)] {
                    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
                    let mut reference = Executable::from_blob(&bytes).unwrap();
                    for _ in 0..accepted {
                        both(&mut checked, &mut reference, 0.0, &all(0.2));
                    }
                    checked.set_non_finite_input_policy(policy);
                    assert_eq!(
                        checked.execute_frame(time, &bad, &NoopDiagnostics).as_ref(),
                        Err(refusal)
                    );
                    same_frame(&checked.live, &reference);
                    // The pending interval goes on, with the error of the last accepted frame.
                    for (t, e) in [(1.5, -0.4), (2.0, 0.5)] {
                        both(&mut checked, &mut reference, t, &all(e));
                    }
                }
            }
        }
    }
}

/// The driver refuses a non-finite boundary input before the frame, and the emit pass refuses one
/// that a block computed. The gather of the block's own inputs stands behind both, so it is
/// reached here by setting the connector: it names the input before any term of the error.
#[test]
fn a_controller_names_the_input_that_is_not_finite() {
    for class in [PID, RESET] {
        for mode in [mode(1), pi(), pd(), pid()] {
            for (input, (value, _, kind)) in [0, 1]
                .into_iter()
                .flat_map(|input| NON_FINITE.map(|bad| (input, bad)))
            {
                let mut b = ModelBuilder::default();
                let (id, u, _) = b.block_real(make(class, core::slice::from_ref(&mode)));
                let schedule = compile(&b.model, &b.blocks).unwrap();
                let mut state = allocate_state(&b.model, &b.blocks).unwrap();
                state.values[u[input].0 as usize] = Real(value);
                let frame = Clock::default().frame(0.0);
                let cell = Cell::new(None);
                let result = eval_with_probe(
                    &mut EvalContext {
                        model: &b.model,
                        schedule: &schedule,
                        blocks: &b.blocks,
                        diagnostics: &NoopDiagnostics,
                        state: &mut state,
                        initial: frame.initial,
                        step: frame.step,
                        skipped: 0.0,
                    },
                    frame.t,
                    Probe::recording(&cell),
                );
                let fault = EvaluationFault {
                    block: id,
                    pass: Pass::Emit,
                    fault: Fault::new(Site::Input(input), kind),
                };
                assert_eq!(result, Err(fault), "{class} {mode:?} input {input}");
            }
        }
    }
}

/// In reference execution the frame that supplies a NaN shows it, and every state has it from the
/// next interval on. A reset puts a value into the integral, but the derivative term of the
/// filter's NaN is still in the output: the way back is a restored snapshot or a new run.
#[test]
fn one_nan_sample_in_reference_execution_stays_to_the_end_of_the_run() {
    let bytes = one_of_each_mode();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    reference.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    let mut frame = |t: f64, values: [Value; 9]| {
        reference
            .execute_frame(t, &values, &NoopDiagnostics)
            .unwrap();
        [0, 1, 2, 3].map(|block| output(&reference, block).to_bits())
    };
    frame(0.0, all(0.25));
    assert_eq!(frame(1.0, all(f64::NAN)), [CANONICAL_NAN; 4]);
    for t in [1.25, 2.0, 2.0, 1e4] {
        assert_eq!(frame(t, all(0.25)), [CANONICAL_NAN; 4], "at {t}");
    }
    assert_eq!(frame(2e4, slots([0.25; 4], true)), [CANONICAL_NAN; 4]);
    for block in 0..4 {
        assert_eq!(region(&reference, block)[0], CANONICAL_NAN);
    }

    // The controller without a derivative term comes back at a reset.
    let bytes = blob(&[(RESET, &[pi(), ("y_reset", Real(0.25))])]);
    let mut reference = Executable::from_blob(&bytes).unwrap();
    reference.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    for (t, e, trigger, y) in [
        (0.0, 0.5, false, 0.5),
        (1.0, f64::NAN, false, f64::NAN),
        (2.0, 0.125, false, f64::NAN),
        (3.0, 0.125, true, 0.25),
        (4.0, 0.125, true, 0.5),
    ] {
        reference
            .execute_frame(t, &[Real(e), Real(0.0), Boolean(trigger)], &NoopDiagnostics)
            .unwrap();
        let shown = output(&reference, 0);
        assert!(
            shown == y || (shown.is_nan() && y.is_nan()),
            "{shown} at {t}"
        );
    }
}

/// The explicit step refused these behind a limit: its anti-windup term, its integral sum or its
/// filter numerator overflowed while the frame showed 1. A held error has a settled integral, and a
/// decay stays between its ends.
#[test]
fn the_largest_errors_behind_a_limit_refuse_no_frame_with_the_default_tuning() {
    let bytes = one_of_each_mode();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    // k*e and k*Nd*(e - xD) are in range; the errors alternate in sign, over short and long steps.
    let largest = f64::MAX / 25.0;
    for (t, e) in [
        (0.0, 0.0),
        (1.0, largest),
        (1.001, largest),
        (3.0, -largest),
        (3.01, 0.0),
        (1e3, largest),
        (1e9, 0.0),
        (1e300, 0.5),
        (1.5e300, 0.5),
    ] {
        both(&mut checked, &mut reference, t, &all(e));
    }
    assert_eq!(
        [0, 1, 2, 3].map(|block| output(&checked.live, block)),
        [1.0, 0.5, 1.0, 1.0]
    );
    // Without a derivative term an error of half the largest double passes, whatever its sign
    // before.
    let mut checked = reset_controller(&[pi()]);
    for (t, e) in [
        (0.0, f64::MAX / 2.0),
        (0.1, -f64::MAX / 2.0),
        (60.0, f64::MAX / 2.0),
        (1e9, 0.5),
    ] {
        let y = controller_frame(&mut checked, t, e, false).unwrap();
        assert!((0.0..=1.0).contains(&y), "{y} at {t}");
    }
}

/// Behind a limit an error near the largest double leaves a tenth of itself in the integral, with
/// the other sign. The same error of the other sign then overflows their sum. The frame that brings
/// it is refused and keeps nothing, so a corrected one passes at the same time or later.
#[test]
fn the_largest_error_and_its_opposite_overflow_the_sum_until_the_frame_is_corrected() {
    for retry in [60.0, 90.0] {
        let mut checked = reset_controller(&[pi()]);
        assert_eq!(
            controller_frame(&mut checked, 0.0, f64::MAX, false),
            Ok(1.0)
        );
        let words = checked.live.state_words().to_vec();
        assert_eq!(
            controller_frame(&mut checked, 60.0, -f64::MAX, false),
            refused(Expression::UnlimitedOutput, NumericKind::NegativeInfinity)
        );
        assert_eq!(checked.live.state_words(), words);
        assert_eq!(controller_frame(&mut checked, retry, 0.5, false), Ok(0.0));
        // What is left returns with Ti*Ni = 0.45 s, or at once with a reset.
        assert_eq!(
            controller_frame(&mut checked, retry + 9.0, 0.5, false),
            Ok(0.0)
        );
        assert_eq!(
            controller_frame(&mut checked, retry + 600.0, 0.5, false),
            Ok(1.0)
        );
    }
}

/// A term of the output beyond the double range is refused at the frame that supplies the error,
/// which names the term. Nothing of that frame is kept, so the next one can be at the same time or
/// later.
#[test]
fn an_overflowing_term_is_refused_at_its_own_frame_and_leaves_nothing() {
    for (gain, e, expression) in [
        (10.0, 1e308, Expression::ProportionalTerm),
        (1.0, 1e308, Expression::DerivativeTerm),
        (1.0, 1.7e307, Expression::ProportionalPlusDerivative),
    ] {
        for (sign, kind) in [
            (1.0, NumericKind::PositiveInfinity),
            (-1.0, NumericKind::NegativeInfinity),
        ] {
            for retry in [1.0, 5.0] {
                let mut checked = reset_controller(&[pid(), ("k", Real(gain))]);
                let mut reference = reset_controller(&[pid(), ("k", Real(gain))]);
                for run in [&mut checked, &mut reference] {
                    controller_frame(run, 0.0, 0.01, false).unwrap();
                }
                assert_eq!(
                    controller_frame(&mut checked, 1.0, sign * e, false),
                    refused(expression, kind)
                );
                same_frame(&checked.live, &reference.live);
                for run in [&mut checked, &mut reference] {
                    controller_frame(run, retry, 0.02, false).unwrap();
                }
                same_frame(&checked.live, &reference.live);
            }
        }
    }
}

/// With `Ni` far above 1 an accepted error can drive the integral past the double range. The
/// frame that ends the interval names the unlimited output, and so does every later one.
#[test]
fn an_overflowing_integral_is_refused_until_a_repeated_time_a_reset_or_older_words_replace_it() {
    let params = [pi(), ("Ni", Real(1e10)), ("y_reset", Real(0.25))];
    let overflow = refused(Expression::UnlimitedOutput, NumericKind::PositiveInfinity);
    let start = || {
        let mut checked = reset_controller(&params);
        controller_frame(&mut checked, 0.0, 0.125, false).unwrap();
        let before = checked.live.state_words().to_vec();
        // At its limit: k*e is in range, and no interval with this error has passed.
        assert_eq!(controller_frame(&mut checked, 1.0, 1e307, false), Ok(1.0));
        (checked, before)
    };
    let (mut checked, _) = start();
    let words = checked.live.state_words().to_vec();
    for (t, e) in [(61.0, 0.125), (61.0, -0.125), (1e6, 0.0), (61.0, 0.125)] {
        assert_eq!(controller_frame(&mut checked, t, e, false), overflow);
        assert_eq!(checked.live.state_words(), words);
    }

    // A frame at the last accepted time ends no interval and replaces the held error. The integral
    // is the 0.25 of the first second.
    assert_eq!(controller_frame(&mut checked, 1.0, 0.125, false), Ok(0.375));
    assert_eq!(controller_frame(&mut checked, 3.0, 0.125, false), Ok(0.875));

    // A reset discards the interval.
    let (mut checked, _) = start();
    assert_eq!(controller_frame(&mut checked, 61.0, 0.125, true), Ok(0.25));
    assert_eq!(controller_frame(&mut checked, 63.0, 0.125, true), Ok(0.75));

    // Words from after the large error hold it; words from before it do not.
    let (_, before) = start();
    for (older, frame, y) in [(&words, 1.0, overflow), (&before, 0.0, Ok(1.0))] {
        let mut resumed = reset_controller(&params);
        controller_frame(&mut resumed, frame, 0.0, false).unwrap();
        resumed.restore_state_words(older).unwrap();
        assert_eq!(controller_frame(&mut resumed, 61.0, 0.125, false), y);
    }
}

/// The filter state moves to a huge held error, and the next ordinary error is then far from it.
/// The refused frame keeps the state from before the interval, so the last accepted time still
/// takes a corrected error. A reset does not help: it needs `P + D` first.
#[test]
fn a_huge_error_refuses_ordinary_ones_after_it_until_a_repeated_time_replaces_it() {
    let overflow = refused(Expression::DerivativeTerm, NumericKind::NegativeInfinity);
    // The derivative term is k*Nd*(e - xD) with k*Nd = 10. An error reached in two steps passes,
    // and is 2e307 from the one before.
    let start = || {
        let mut checked = reset_controller(&[pid(), ("y_reset", Real(0.25))]);
        for (t, e, y) in [(0.0, 0.0, 0.0), (1.0, 1.6e307, 1.0), (2.0, 3.0e307, 1.0)] {
            assert_eq!(controller_frame(&mut checked, t, e, false), Ok(y));
        }
        checked
    };
    let mut checked = start();
    for t in [3.0, 60.0, 1e6] {
        for trigger in [false, true] {
            assert_eq!(controller_frame(&mut checked, t, 0.5, trigger), overflow);
        }
    }
    // At 2 s the filter state is still 1.6e307, which an ordinary error is near enough to.
    assert_eq!(controller_frame(&mut checked, 2.0, 0.5, false), Ok(0.0));
    // The filter then returns to the error at its own rate. What the huge errors left in the
    // integral goes with the anti-windup time constant while the output is at a limit, or at once
    // with a reset.
    controller_frame(&mut checked, 3.0, 0.5, false).unwrap();
    let left = f64::from_bits(region(&checked.live, 0)[0]);
    assert!(left.abs() > 1e300, "{left:e}");
    assert_eq!(controller_frame(&mut checked, 4.0, 0.5, true), Ok(0.25));
    let words = [-0.25, 0.5, 0.5].map(f64::to_bits);
    assert_eq!(region(&checked.live, 0)[..3], words);
}

/// One more frame accepted after the huge error, and the filter state is at that error when the
/// interval of the last accepted frame begins. A repeated time then keeps the huge state, as after
/// a huge first error, and only a new load leaves it: fresh, or with words from before the error.
#[test]
fn a_further_frame_after_a_huge_error_leaves_a_new_load_as_the_way_out() {
    let overflow = refused(Expression::DerivativeTerm, NumericKind::NegativeInfinity);
    let mut checked = reset_controller(&[pid()]);
    assert_eq!(controller_frame(&mut checked, 0.0, 0.0, false), Ok(0.0));
    let before = checked.live.state_words().to_vec();
    for (t, e) in [(1.0, 1.6e307), (2.0, 3.0e307), (3.0, 3.0e307)] {
        assert_eq!(controller_frame(&mut checked, t, e, false), Ok(1.0));
    }
    let words = checked.live.state_words().to_vec();
    assert_eq!(f64::from_bits(region(&checked.live, 0)[1]), 3.0e307);
    for (t, e) in [(4.0, 0.5), (3.0, 0.5), (3.0, 0.0), (3.0, -0.5), (1e6, 0.5)] {
        for trigger in [false, true] {
            assert_eq!(controller_frame(&mut checked, t, e, trigger), overflow);
            assert_eq!(checked.live.state_words(), words);
        }
    }
    let mut fresh = reset_controller(&[pid()]);
    assert_eq!(controller_frame(&mut fresh, 4.0, 0.5, false), Ok(0.5));
    let mut resumed = reset_controller(&[pid()]);
    controller_frame(&mut resumed, 0.0, 0.0, false).unwrap();
    resumed.restore_state_words(&before).unwrap();
    assert!(controller_frame(&mut resumed, 4.0, 0.5, false).is_ok());
}

/// Just inside the range of the derivative term, that term and what the error left in the integral
/// overflow together, and the receipt names the sum. The term itself is finite, so a reset helps.
#[test]
fn an_error_just_inside_the_derivative_range_refuses_ordinary_ones_by_the_sum() {
    let overflow = refused(Expression::UnlimitedOutput, NumericKind::NegativeInfinity);
    let start = || {
        let mut checked = reset_controller(&[pid(), ("y_reset", Real(0.25))]);
        for (t, e, y) in [(0.0, 0.0, 0.0), (1.0, 1.6e307, 1.0), (2.0, 1.79e307, 1.0)] {
            assert_eq!(controller_frame(&mut checked, t, e, false), Ok(y));
        }
        checked
    };
    let mut checked = start();
    for t in [12.0, 60.0, 1e6] {
        assert_eq!(controller_frame(&mut checked, t, 0.5, false), overflow);
    }
    assert_eq!(controller_frame(&mut checked, 2.0, 0.5, false), Ok(0.0));
    assert!(controller_frame(&mut checked, 12.0, 0.5, false).is_ok());
    // `y_reset` is lost in the rounding beside a term of 1.79e308, so its first frame gives 0. The
    // filter is back at the error by the next one.
    let mut checked = start();
    assert_eq!(controller_frame(&mut checked, 12.0, 0.5, true), Ok(0.0));
    assert!(controller_frame(&mut checked, 13.0, 0.5, false).is_ok());
    assert_eq!(controller_frame(&mut checked, 14.0, 0.5, true), Ok(0.25));
}

/// The first frame seeds the filter state from its own error, whatever its size, and shows
/// `yd_start`. A repeated time keeps that state, so nothing but a new load leaves it.
#[test]
fn a_huge_first_error_refuses_every_ordinary_frame_after_it() {
    let overflow = refused(Expression::DerivativeTerm, NumericKind::NegativeInfinity);
    let mut checked = reset_controller(&[pid()]);
    assert_eq!(controller_frame(&mut checked, 0.0, 1e308, false), Ok(1.0));
    let words = checked.live.state_words().to_vec();
    for t in [0.0, 1.0, 1e6] {
        for trigger in [false, true] {
            assert_eq!(controller_frame(&mut checked, t, 0.5, trigger), overflow);
            assert_eq!(checked.live.state_words(), words);
        }
    }
    let mut again = reset_controller(&[pid()]);
    assert_eq!(controller_frame(&mut again, 0.0, 0.5, false), Ok(0.5));
    assert!(controller_frame(&mut again, 1.0, 0.5, false).is_ok());
}

/// A frame another block refuses keeps nothing: not the states up to its time, not the error it
/// brought, not its trigger.
#[test]
fn a_refused_frame_moves_no_state_and_holds_no_error() {
    let bytes = blob(&[
        ("CDL.Reals.Divide", &[]),
        (RESET, &[pid(), ("y_reset", Real(0.25))]),
    ]);
    let frame = |divisor: f64, e: f64, trigger: bool| {
        [
            Real(1.0),
            Real(divisor),
            Real(e),
            Real(0.0),
            Boolean(trigger),
        ]
    };
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    both(&mut checked, &mut reference, 0.0, &frame(1.0, 0.1, false));
    both(&mut checked, &mut reference, 0.5, &frame(1.0, 0.3, false));
    assert!(matches!(
        checked.execute_frame(1.0, &frame(0.0, -70.0, true), &NoopDiagnostics),
        Err(CheckedFrameError::Numeric {
            source: NumericFault {
                origin: NumericOrigin::Block { index: 0, .. },
                ..
            }
        })
    ));
    same_frame(&checked.live, &reference);
    // The trigger of the refused frame is no history: its rise is still to come.
    both(&mut checked, &mut reference, 2.0, &frame(1.0, 0.2, true));
    assert_eq!(output(&checked.live, 1), 0.25);
}

#[test]
fn a_repeated_time_changes_only_the_held_error_in_either_mode() {
    let bytes = one_of_each_mode();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    // The filter states start at -0.0, which a step of zero length would turn into +0.0.
    both(&mut checked, &mut reference, 0.0, &all(-0.0));
    let (zero, minus) = (0, (-0.0f64).to_bits());
    for t in [0.0, -0.0] {
        both(
            &mut checked,
            &mut reference,
            t,
            &slots([4.0, -7.0, 0.5, 2.0], false),
        );
        assert_eq!(region(&reference, 0), [zero, 4.0f64.to_bits()]);
        assert_eq!(region(&reference, 1), [minus, (-7.0f64).to_bits()]);
        assert_eq!(region(&reference, 2), [zero, minus, 0.5f64.to_bits()]);
        assert_eq!(region(&reference, 3), [zero, minus, 2.0f64.to_bits(), 0]);
    }
}

/// Words taken between two frames, with an interval pending, restored into an executable that has
/// run other frames: the run goes on bit for bit, from every frame of a script that reaches both
/// limits, leaves them inside an interval, repeats a time and resets.
#[test]
fn words_restored_at_every_frame_continue_bit_for_bit() {
    let bytes = one_of_each_mode();
    let script = [
        (0.1, slots([0.7, -1.1, 0.2, 0.3], false)),
        (0.4, slots([0.3, 0.3, 9.1, -0.4], false)),
        (1.3, slots([-0.9, 0.2, -4.3, 0.1], true)),
        (1.3, slots([1.7, 0.6, 5.7, 0.6], true)),
        (2.6, slots([0.4, 7.9, 3.1, -8.0], false)),
        (3.7, slots([-3.1, -8.8, -0.3, 3.0], true)),
        (9.9, slots([0.3, 0.8, 0.9, 0.2], false)),
        (10.2, slots([0.2, 0.1, 0.4, 0.4], true)),
    ];
    for cut in 1..script.len() {
        let mut whole = Executable::from_blob(&bytes).unwrap();
        for (t, values) in &script[..cut] {
            whole.execute_frame(*t, values, &NoopDiagnostics).unwrap();
        }
        // The other run reaches the same clock with other inputs, so its words differ.
        let mut resumed = CheckedExecutable::from_blob(&bytes).unwrap();
        for (t, _) in &script[..cut] {
            resumed
                .execute_frame(*t, &all(-40.0), &NoopDiagnostics)
                .unwrap();
        }
        assert_ne!(resumed.live.state_words(), whole.state_words());
        resumed.restore_state_words(whole.state_words()).unwrap();
        for (t, values) in &script[cut..] {
            both(&mut resumed, &mut whole, *t, values);
        }
    }
}

/// A NaN or infinite state or held error is a legal continuation of a reference run and is refused
/// by checked execution, before its words are installed.
#[test]
fn checked_execution_refuses_non_finite_words_and_changes_nothing() {
    let bytes = one_of_each_mode();
    // The Real words of the four blocks; the last word is a trigger.
    let real_words = 2 + 2 + 3 + 3;
    for word in 0..real_words {
        for (value, ..) in NON_FINITE {
            let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
            let mut reference = Executable::from_blob(&bytes).unwrap();
            both(&mut checked, &mut reference, 0.0, &all(0.2));
            let good = reference.state_words().to_vec();
            assert_eq!(good.len(), real_words + 1);
            let mut words = good.clone();
            words[word] = value.to_bits();
            assert!(
                matches!(
                    checked.restore_state_words(&words),
                    Err(CheckedStateWordsError::Numeric { .. })
                ),
                "word {word}"
            );
            assert_eq!(checked.live.state_words(), good);
            assert_eq!(reference.restore_state_words(&words), Ok(()), "word {word}");
        }
    }
}
