//! `Derivative`, `LimitSlewRate` and `Ramp` in checked and in reference execution (issue #1213):
//! a NaN input is refused at its frame by the one and stays in the state of the other (decision D7
//! of the design note), an extreme but finite input refuses no later frame, and words restored
//! between two frames continue the run.

use super::*;

const DERIVATIVE: &str = "CDL.Reals.Derivative";
const LIMITER: &str = "CDL.Reals.LimitSlewRate";
const RAMP: &str = "CDL.Reals.Ramp";

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
/// A NaN with its sign set and a payload.
const PAYLOAD_NAN: f64 = f64::from_bits(0xfff8_0000_dead_beef);

/// The rates and the time constant of both limiters.
const LIMITS: [(&str, Value); 3] = [
    ("raisingSlewRate", Real(2.0)),
    ("fallingSlewRate", Real(-3.0)),
    ("Td", Real(0.5)),
];

/// One block of each of the three classes, each input on its own slot.
fn one_of_each_decay() -> Vec<u8> {
    blob(&[
        (DERIVATIVE, &[("y_start", Real(0.0))]),
        (LIMITER, &LIMITS),
        (RAMP, &LIMITS),
    ])
}

/// The slots of [`one_of_each_decay`]: the derivative's `k`, `T` and `u`, the limiter's `u`, and
/// the ramp's `u` and `active`.
fn frame_of(k: f64, t_const: f64, u: [f64; 3], active: bool) -> [Value; 6] {
    [
        Real(k),
        Real(t_const),
        Real(u[0]),
        Real(u[1]),
        Real(u[2]),
        Boolean(active),
    ]
}

/// The gain and the time constant at 1, every `u` the same and the ramp active.
fn all(u: f64) -> [Value; 6] {
    frame_of(1.0, 1.0, [u; 3], true)
}

fn run<'a>(executable: &mut Executable<'_>, frames: impl IntoIterator<Item = &'a (f64, f64)>) {
    for &(t, u) in frames {
        executable
            .execute_frame(t, &all(u), &NoopDiagnostics)
            .unwrap();
    }
}

#[test]
fn a_non_finite_input_is_refused_and_the_state_stays_bit_identical() {
    let bytes = one_of_each_decay();
    for (value, kind, _) in NON_FINITE {
        for slot in 0..5 {
            let mut bad = all(4.0);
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
                        checked
                            .execute_frame(0.0, &all(2.0), &NoopDiagnostics)
                            .unwrap();
                        run(&mut reference, &[(0.0, 2.0)]);
                    }
                    checked.set_non_finite_input_policy(policy);
                    let words = checked.live.state_words().to_vec();
                    assert_eq!(
                        checked.execute_frame(time, &bad, &NoopDiagnostics).as_ref(),
                        Err(refusal)
                    );
                    assert_eq!(checked.live.state_words(), words);
                    same_frame(&checked.live, &reference);
                    // The pending interval goes on, with the input of the last accepted frame.
                    for (t, u) in [(1.5, -4.0), (2.0, 0.5)] {
                        checked.execute_frame(t, &all(u), &NoopDiagnostics).unwrap();
                        run(&mut reference, &[(t, u)]);
                        same_frame(&checked.live, &reference);
                    }
                }
            }
        }
    }
}

/// The driver refuses a non-finite boundary input before the frame, and the emit pass refuses one
/// that a block computed. What the classes themselves observe stands behind both, so it is reached
/// here by setting the connector. A block that reads its input at emit names the input; an enabled
/// limiter and an active ramp read it only to hold it, and the commit names the word.
#[test]
fn each_class_names_the_input_or_the_word_that_would_hold_it() {
    let enabled = LIMITS.to_vec();
    let mut disabled = enabled.clone();
    disabled.push(("enable", Boolean(false)));
    let on = [Boolean(true)];
    let off = [Boolean(false)];
    let held = |word| (Pass::Commit, Site::State(word));
    let read = |input| (Pass::Emit, Site::Input(input));
    type Case<'a> = (
        &'a str,
        &'a [(&'a str, Value)],
        usize,
        &'a [Value],
        (Pass, Site),
    );
    let cases: [Case<'_>; 7] = [
        (DERIVATIVE, &[], 0, &[], read(0)),
        (DERIVATIVE, &[], 1, &[], read(1)),
        (DERIVATIVE, &[], 2, &[], read(2)),
        (LIMITER, &enabled, 0, &[], held(1)),
        (LIMITER, &disabled, 0, &[], read(0)),
        (RAMP, &enabled, 0, &on, held(2)),
        (RAMP, &enabled, 0, &off, read(0)),
    ];
    for (class, params, input, active, (pass, site)) in cases {
        for (value, _, kind) in NON_FINITE {
            let mut b = ModelBuilder::default();
            let (id, u, _) = b.block_real(make(class, params));
            let schedule = compile(&b.model, &b.blocks).unwrap();
            let mut state = allocate_state(&b.model, &b.blocks).unwrap();
            for port in &u {
                state.values[port.0 as usize] = Real(1.0);
            }
            if let [active] = active {
                state.values[u[1].0 as usize] = active.clone();
            }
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
            state.values[u[input].0 as usize] = Real(value);
            assert_eq!(
                frame(&mut state, 1.0),
                Err(EvaluationFault {
                    block: id,
                    pass,
                    fault: Fault::new(site, kind),
                }),
                "{class} {active:?} input {input}"
            );
        }
    }
}

#[test]
fn one_nan_sample_in_reference_execution_stays_to_the_end_of_the_run() {
    let bytes = one_of_each_decay();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    reference.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    run(&mut reference, &[(0.0, 1.0), (1.0, PAYLOAD_NAN)]);
    // The frame that supplies it: the derivative's output reads it, the other two show the
    // response up to that time.
    let shown = |reference: &Executable<'_>| [0, 1, 2].map(|i| output(reference, i).to_bits());
    let one = 1.0f64.to_bits();
    assert_eq!(shown(&reference), [CANONICAL_NAN, one, one]);
    assert_eq!(region(&reference, 0)[..3], [one, 0, CANONICAL_NAN]);
    assert_eq!(region(&reference, 1), [one, CANONICAL_NAN]);
    assert_eq!(region(&reference, 2), [one, 1, CANONICAL_NAN]);
    // From the next frame on it is each output, over short and over saturating steps and over a
    // repeated time, whatever finite input follows.
    for t in [1.25, 2.0, 2.0, 3.0, 1e4, 1e9] {
        run(&mut reference, &[(t, 5.0)]);
        assert_eq!(shown(&reference), [CANONICAL_NAN; 3], "at {t}");
        for block in 0..3 {
            assert_eq!(region(&reference, block)[0], CANONICAL_NAN, "at {t}");
        }
    }
    // A rising `active` is the one reinitialisation among the three classes.
    let off = frame_of(1.0, 1.0, [5.0; 3], false);
    reference
        .execute_frame(2e9, &off, &NoopDiagnostics)
        .unwrap();
    assert_eq!(
        shown(&reference),
        [CANONICAL_NAN, CANONICAL_NAN, 5.0f64.to_bits()]
    );
    assert_eq!(region(&reference, 2)[0], CANONICAL_NAN);
    run(&mut reference, &[(3e9, 7.0), (4e9, 7.0)]);
    assert_eq!(
        shown(&reference),
        [CANONICAL_NAN, CANONICAL_NAN, 7.0f64.to_bits()]
    );
}

/// The step of the integrating classes can overflow, and then every later frame is refused until
/// the held input goes. A decay or a limited rate ends between the state and the input, so the
/// largest finite inputs overflow no step of these classes. (The output of `Derivative` is a
/// difference times a gain, and has its own test below.)
#[test]
fn the_largest_finite_inputs_overflow_no_step() {
    let bytes = one_of_each_decay();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    // The derivative stays away from the extremes here: its own output is a difference.
    let frame = |u: f64| frame_of(1.0, 1.0, [0.0, u, u], true);
    for (t, u) in [
        (0.0, -f64::MAX),
        (0.0, f64::MAX),
        (1.0, -f64::MAX),
        (1e3, f64::MAX),
        (1e300, 0.0),
        (1.5e300, 0.0),
    ] {
        checked
            .execute_frame(t, &frame(u), &NoopDiagnostics)
            .unwrap();
    }
    // Both limiters rise at 2 per second from the most negative double, by less than its size.
    assert!(output(&checked.live, 1).is_finite());
    assert_eq!(
        output(&checked.live, 1).to_bits(),
        output(&checked.live, 2).to_bits()
    );

    // The derivative's difference overflows at the frame that reverses `u`. That frame is refused
    // and keeps nothing, and the next one is accepted.
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let derivative = |u: f64| frame_of(1.0, 1.0, [u, 0.0, 0.0], true);
    checked
        .execute_frame(0.0, &derivative(-f64::MAX), &NoopDiagnostics)
        .unwrap();
    let words = checked.live.state_words().to_vec();
    let refusal = checked.execute_frame(1.0, &derivative(f64::MAX), &NoopDiagnostics);
    assert!(
        matches!(
            refusal,
            Err(CheckedFrameError::Numeric {
                source: NumericFault {
                    kind: NumericKind::PositiveInfinity,
                    origin: NumericOrigin::Block {
                        index: 0,
                        pass: NumericPass::Emit,
                        ..
                    },
                }
            })
        ),
        "{refusal:?}"
    );
    assert_eq!(checked.live.state_words(), words);
    checked
        .execute_frame(1.0, &derivative(-f64::MAX), &NoopDiagnostics)
        .unwrap();
    assert_eq!(output(&checked.live, 0).to_bits(), 0);
}

/// A frame that gives the derivative `k`, `T = 1` and `u`, and the bits of its output.
fn derivative_frame(
    checked: &mut CheckedExecutable<'_>,
    (t, k, u): (f64, f64, f64),
) -> Result<u64, CheckedFrameError> {
    let values = frame_of(k, 1.0, [u, 0.0, 0.0], true);
    checked.execute_frame(t, &values, &NoopDiagnostics)?;
    Ok(output(&checked.live, 0).to_bits())
}

/// Whether the derivative's output overflowed downward, from a state far above `u`.
fn overflows_downward(frame: &Result<u64, CheckedFrameError>) -> bool {
    matches!(
        frame,
        Err(CheckedFrameError::Numeric {
            source: NumericFault {
                kind: NumericKind::NegativeInfinity,
                origin: NumericOrigin::Block {
                    index: 0,
                    pass: NumericPass::Emit,
                    ..
                },
            }
        })
    )
}

/// The output of `Derivative` can overflow because the interval took its state toward a huge held
/// `u`. The refused frame keeps the state from before that interval, so a frame at the last
/// accepted time with a corrected `u` is accepted, and the interval then follows that `u`.
#[test]
fn a_corrected_input_at_the_last_accepted_time_frees_a_derivative_from_a_huge_one() {
    let bytes = one_of_each_decay();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut frame = |t, k, u| derivative_frame(&mut checked, (t, k, u));
    assert_eq!(frame(0.0, 1.0, 0.0).unwrap(), 0);
    // The huge `u` is accepted: the state is still 0, and the gain is 1.
    assert_eq!(frame(1.0, 1.0, 1.7e308).unwrap(), 1.7e308f64.to_bits());
    // Each interval from there ends with the state near it.
    for t in [2.0, 50.0, 1e6] {
        let refused = frame(t, 10.0, 5.0);
        assert!(overflows_downward(&refused), "at {t}: {refused:?}");
    }
    assert_eq!(frame(1.0, 10.0, 5.0).unwrap(), 50.0f64.to_bits());
    assert_eq!(frame(50.0, 10.0, 5.0).unwrap(), 0);
}

/// Where the state was huge at the last accepted frame already, a corrected `u` at that time does
/// not help. After the first frame the state itself does not overflow, so frames that keep the
/// gain down are accepted, and the state leaves.
#[test]
fn a_derivative_with_a_huge_state_is_refused_until_a_small_gain_lets_it_decay() {
    let bytes = one_of_each_decay();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut frame = |t, k, u| derivative_frame(&mut checked, (t, k, u));
    // `x` starts at `u`, so the first output is zero.
    assert_eq!(frame(0.0, 10.0, 1e308).unwrap(), 0);
    // `10 * (20 - x)` overflows at every time, the last accepted one included.
    for t in [0.0, 1.0, 2.0] {
        let refused = frame(t, 10.0, 20.0);
        assert!(overflows_downward(&refused), "at {t}: {refused:?}");
    }
    // A `u` near the state is accepted at the same gain: the difference is what overflows.
    assert_eq!(frame(1.0, 10.0, 1e308).unwrap(), 0);
    // With `k = 0` the frame passes and holds the corrected input, and `x` becomes that input.
    assert_eq!(frame(2.0, 0.0, 20.0).unwrap(), (-0.0f64).to_bits());
    assert!(
        frame(3.0, 10.0, 20.0).is_err(),
        "one time constant is short"
    );
    assert_eq!(frame(800.0, 0.0, 20.0).unwrap(), 0);
    assert_eq!(frame(801.0, 10.0, 21.0).unwrap(), 10.0f64.to_bits());
}

/// A frame another block refuses keeps nothing: not the state up to its time, not the inputs it
/// brought. The next frame responds from the last accepted frame, over the longer step.
#[test]
fn a_refused_frame_moves_no_state_and_holds_no_input() {
    let bytes = blob(&[
        ("CDL.Reals.Divide", &[]),
        (DERIVATIVE, &[("y_start", Real(0.0))]),
        (LIMITER, &LIMITS),
        (RAMP, &LIMITS),
    ]);
    let with_divisor = |divisor: f64, rest: [Value; 6]| {
        let mut values = vec![Real(1.0), Real(divisor)];
        values.extend(rest);
        values
    };
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    for u in [0.0, 100.0] {
        let first = with_divisor(1.0, all(u));
        checked
            .execute_frame(0.0, &first, &NoopDiagnostics)
            .unwrap();
        reference
            .execute_frame(0.0, &first, &NoopDiagnostics)
            .unwrap();
    }
    let refused = with_divisor(0.0, frame_of(3.0, 0.1, [-700.0; 3], false));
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
    // Forty time constants bring the derivative's state to its input; the limiters rise at 2 per second.
    let last = with_divisor(1.0, frame_of(1.0, 1.0, [101.0, 0.0, 0.0], true));
    checked
        .execute_frame(40.0, &last, &NoopDiagnostics)
        .unwrap();
    reference
        .execute_frame(40.0, &last, &NoopDiagnostics)
        .unwrap();
    same_frame(&checked.live, &reference);
    let y = [1, 2, 3].map(|block| output(&checked.live, block));
    assert_eq!(y, [1.0, 80.0, 80.0]);
}

#[test]
fn a_repeated_time_changes_only_the_held_words_in_either_mode() {
    let bytes = one_of_each_decay();
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    // Each state starts at -0.0, which a step of zero length would turn into +0.0.
    checked
        .execute_frame(0.0, &all(-0.0), &NoopDiagnostics)
        .unwrap();
    run(&mut reference, &[(0.0, -0.0)]);
    let zero = (-0.0f64).to_bits();
    for t in [0.0, -0.0] {
        let second = frame_of(4.0, 0.25, [-7.0, 9.0, 11.0], true);
        checked.execute_frame(t, &second, &NoopDiagnostics).unwrap();
        reference
            .execute_frame(t, &second, &NoopDiagnostics)
            .unwrap();
        same_frame(&checked.live, &reference);
        assert_eq!(
            region(&reference, 0),
            [zero, 0, (-7.0f64).to_bits(), 0.25f64.to_bits()]
        );
        assert_eq!(region(&reference, 1), [zero, 9.0f64.to_bits()]);
        assert_eq!(region(&reference, 2), [zero, 1, 11.0f64.to_bits()]);
    }
}

/// Words taken between two frames, with an interval pending, restored into an executable that has
/// run other frames: the run goes on bit for bit, from every frame of a script whose steps end at
/// the limiting rate, past the switch and in the lag, with `active` rising and falling.
#[test]
fn words_restored_at_every_frame_continue_bit_for_bit() {
    let bytes = one_of_each_decay();
    let script = [
        (0.1, frame_of(1.0, 0.7, [0.7, -1.1, 0.2], true)),
        (0.4, frame_of(1.0, 0.3, [0.3, 2.3, 9.1], true)),
        (1.3, frame_of(0.5, 0.0, [-0.9, 0.2, -4.3], false)),
        (1.3, frame_of(0.5, 2.0, [1.7, 0.6, 5.7], true)),
        (2.6, frame_of(2.0, 0.6, [0.4, 7.9, 3.1], true)),
        (3.7, frame_of(2.0, 0.6, [0.1, -8.8, 3.3], true)),
        (9.9, frame_of(1.5, 0.6, [0.3, 0.8, 0.9], true)),
        (10.2, frame_of(1.5, 0.6, [0.2, 0.1, 0.4], false)),
    ];
    for cut in 1..script.len() {
        let mut whole = Executable::from_blob(&bytes).unwrap();
        for (t, values) in &script[..cut] {
            whole.execute_frame(*t, values, &NoopDiagnostics).unwrap();
        }
        // The other run reaches the same clock with other inputs, so its words differ.
        let mut resumed = CheckedExecutable::from_blob(&bytes).unwrap();
        for (t, _) in &script[..cut] {
            let other = frame_of(3.0, 9.0, [40.0, 50.0, 60.0], false);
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

/// A step divided by a held time constant that no frame could have stored would leave the domain
/// of the decay, so the words are refused whole. A non-finite held `u` is a legal continuation of
/// a reference run and is refused by checked execution alone.
#[test]
fn restored_words_no_frame_could_hold_are_refused_and_change_nothing() {
    let bytes = one_of_each_decay();
    let start = || {
        let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
        let mut reference = Executable::from_blob(&bytes).unwrap();
        checked
            .execute_frame(0.0, &all(2.0), &NoopDiagnostics)
            .unwrap();
        run(&mut reference, &[(0.0, 2.0)]);
        (checked, reference)
    };
    // The words of the three blocks in order: `x`, latch, `u`, `T`; `y`, `u`; `y`, `active`, `u`.
    let (mut checked, mut reference) = start();
    let good = reference.state_words().to_vec();
    assert_eq!(good.len(), 9);
    for held_t in [0.0, -1.0, 0.99e-13, f64::NAN] {
        let mut words = good.clone();
        words[3] = held_t.to_bits();
        let refusal = StateWordsRefusal::InvalidRegion { block: 0 };
        assert_eq!(reference.restore_state_words(&words), Err(refusal));
        assert_eq!(
            checked.restore_state_words(&words),
            Err(CheckedStateWordsError::Structural { source: refusal })
        );
        assert_eq!(reference.state_words(), good);
        assert_eq!(checked.live.state_words(), good);
    }
    for word in [0, 2, 4, 5, 6, 8] {
        let (mut checked, mut reference) = start();
        let mut words = good.clone();
        words[word] = CANONICAL_NAN;
        assert!(
            matches!(
                checked.restore_state_words(&words),
                Err(CheckedStateWordsError::Numeric { .. })
            ),
            "word {word}"
        );
        assert_eq!(checked.live.state_words(), good);
        assert_eq!(reference.restore_state_words(&words), Ok(()), "word {word}");
        run(&mut reference, &[(1.0, 2.0)]);
        let block = [0, 0, 0, 0, 1, 1, 2, 2, 2][word];
        assert!(output(&reference, block).is_nan(), "word {word}");
    }
}

/// A ramp that turned inactive with a NaN inside keeps it, frozen, and no frame reads it before
/// `active` rises again and replaces it. So checked execution takes over from such a reference
/// run: it accepts the words and refuses none of the frames that follow.
#[test]
fn a_nan_an_inactive_ramp_keeps_refuses_no_checked_frame() {
    let bytes = blob(&[(RAMP, &LIMITS)]);
    let mut reference = Executable::from_blob(&bytes).unwrap();
    reference.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
    let mut frame = |t: f64, u: f64, active: bool| {
        reference
            .execute_frame(t, &[Real(u), Boolean(active)], &NoopDiagnostics)
            .unwrap();
    };
    frame(0.0, 1.0, true);
    frame(1.0, f64::NAN, true);
    frame(2.0, 5.0, false);
    // The internal value, the previous `active` and the held `u`.
    let words = reference.state_words().to_vec();
    assert_eq!(words, [CANONICAL_NAN, 0, 5.0f64.to_bits()]);

    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    for t in [0.0, 1.0, 2.0] {
        checked
            .execute_frame(t, &[Real(0.0), Boolean(false)], &NoopDiagnostics)
            .unwrap();
    }
    checked.restore_state_words(&words).unwrap();
    for (t, u, active, y) in [
        (3.0, 6.0, false, 6.0),
        (4.0, 7.0, true, 7.0),
        (5.0, 7.0, true, 7.0),
    ] {
        checked
            .execute_frame(t, &[Real(u), Boolean(active)], &NoopDiagnostics)
            .unwrap();
        assert_eq!(output(&checked.live, 0), y, "{t}");
    }
}
