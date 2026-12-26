//! The rules of `docs/design/block-wise-hold.md` §1 on `CDL.Reals.PID` and `PIDWithReset`: what the
//! first frame, a zero step, a reset and a non-finite held error do to each state word, and what
//! each pass writes.

use oce_model::{SimpleController, Value};

use super::{assert_near, assert_trace_bits, cfg, drive_pid, init_region, pid_inputs};
use super::{pid_reset_inputs, real, state, tick};
use crate::pid::ControllerConfig;
use crate::tests::clocked_region::Region;
use crate::{Block, NoopDiagnostics, Pid, PidWithReset};

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
/// A NaN with its sign set and a payload.
const PAYLOAD_NAN: u64 = 0xfff8_0000_dead_beef;
/// The state words of the PID mode, in either class; `PREVIOUS_TRIGGER` in `PIDWithReset` only.
const INTEGRAL: usize = 0;
const FILTER: usize = 1;
const HELD_ERROR: usize = 2;
const PREVIOUS_TRIGGER: usize = 3;

/// `k = Ti = Td = Nd = 1` and `Ni = 0.9`, the limits 100 away.
fn unit_config(controller_type: SimpleController) -> ControllerConfig {
    ControllerConfig {
        ti: 1.0,
        td: 1.0,
        nd: 1.0,
        y_reset: 5.0,
        ..cfg(controller_type)
    }
}

/// The two classes in each mode with state. `PIDWithReset` reads a third input.
fn blocks() -> Vec<(SimpleController, Box<dyn Block>)> {
    [
        SimpleController::Pi,
        SimpleController::Pd,
        SimpleController::Pid,
    ]
    .into_iter()
    .flat_map(|mode| {
        let config = unit_config(mode);
        [
            (mode, Box::new(Pid { config }) as Box<dyn Block>),
            (mode, Box::new(PidWithReset { config })),
        ]
    })
    .collect()
}

fn inputs(block: &dyn Block, e: f64) -> Vec<Value> {
    let mut inputs = vec![Value::Real(e), Value::Real(0.0)];
    if block.signature().inputs.len() == 3 {
        inputs.push(Value::Boolean(false));
    }
    inputs
}

#[test]
fn the_first_frame_emits_its_start_values_and_holds_its_error() {
    for start in [-7.5, 0.0, 1.7e9] {
        let config = ControllerConfig {
            xi_start: 3.0,
            yd_start: 0.25,
            ..unit_config(SimpleController::Pid)
        };
        let block = PidWithReset { config };
        let mut region = init_region(&block);
        assert_eq!(region[..], [3.0f64.to_bits(), 0, 0, 0]);
        let y = tick(
            &block,
            &pid_reset_inputs(2.5, 0.5, true),
            &mut region,
            start,
        );
        assert_eq!(real(&y), 2.0 + 0.25 + 3.0);
        // The filter state gives a derivative term of yd_start; the trigger is stored, not acted on.
        let words = [3.0f64, 1.75, 2.0].map(f64::to_bits);
        assert_eq!(region[..3], words, "from {start}");
        assert_eq!(region[PREVIOUS_TRIGGER], 1);
    }
}

#[test]
fn an_interval_takes_the_error_of_the_frame_that_starts_it() {
    // The error is normalised before it is held: revAct * (u_s - u_m) / r.
    let config = ControllerConfig {
        r: 4.0,
        reverse_acting: false,
        ..unit_config(SimpleController::Pi)
    };
    let block = Pid { config };
    let (trace, region) = drive_pid(
        &block,
        &[(0.0, 1.0, 9.0), (1.0, 5.0, 1.0), (3.0, 100.0, 100.0)],
    );
    // e = 2, then -1, then 0: xI is 0, then 2, then 2 - 2.
    assert_trace_bits(&trace, &[2.0, 1.0, 0.0].map(f64::to_bits));
    assert_eq!(region[..], [0.0f64, -0.0].map(f64::to_bits));
}

#[test]
fn a_zero_step_keeps_both_states_and_replaces_the_held_error() {
    for (mode, block) in blocks() {
        let block = block.as_ref();
        let error = block.state_len() - 1 - block.settled_event_inputs().len();
        let mut region = init_region(block);
        tick(block, &inputs(block, 1.0), &mut region, 0.0);
        tick(block, &inputs(block, 2.0), &mut region, 0.5);
        // States that no step could keep by adding a zero to them: `-0.0`, and beside it one that
        // `x + (e - x) * 0` turns into a NaN.
        for word in [(-0.0f64).to_bits(), f64::INFINITY.to_bits()] {
            for state in 0..error {
                region[state] = word;
            }
            for (t, e) in [(0.5, 5.0), (0.5, -9.0), (0.5, f64::NAN), (0.5, 10.0)] {
                tick(block, &inputs(block, e), &mut region, t);
                assert!(region[..error].iter().all(|kept| *kept == word), "{mode:?}");
                assert_eq!(
                    region[error],
                    oce_model::determinism::canonicalize_real(e).to_bits()
                );
            }
        }
        // A time of `-0.0` after `+0.0` is a zero step by value.
        let mut region = init_region(block);
        tick(block, &inputs(block, 1.0), &mut region, 0.0);
        let before = region[..error].to_vec();
        tick(block, &inputs(block, 4.0), &mut region, -0.0);
        assert_eq!(region[..error], before[..], "{mode:?}");
        assert_eq!(region[error], 4.0f64.to_bits());
    }
}

#[test]
fn the_last_error_of_a_repeated_time_is_the_one_integrated() {
    let block = Pid {
        config: unit_config(SimpleController::Pi),
    };
    let steps = [
        (0.0, 1.0, 0.0),
        (0.0, f64::NAN, 0.0),
        (0.0, 7.0, 0.0),
        (2.0, 1.0, 0.0),
    ];
    let (trace, _) = drive_pid(&block, &steps);
    assert_trace_bits(
        &trace,
        &[
            1.0f64.to_bits(),
            CANONICAL_NAN,
            7.0f64.to_bits(),
            15.0f64.to_bits(),
        ],
    );
}

#[test]
fn a_nan_error_shows_at_its_frame_and_stays_in_the_states() {
    for (mode, block) in blocks() {
        let block = block.as_ref();
        let mut region = init_region(block);
        tick(block, &inputs(block, 1.0), &mut region, 0.0);
        let y = tick(
            block,
            &inputs(block, f64::from_bits(PAYLOAD_NAN)),
            &mut region,
            1.0,
        );
        assert_eq!(real(&y).to_bits(), CANONICAL_NAN, "{mode:?}");
        let error = block.state_len() - 1 - block.settled_event_inputs().len();
        assert!(
            region[..error]
                .iter()
                .all(|w| f64::from_bits(*w).is_finite())
        );
        assert_eq!(region[error], CANONICAL_NAN);
        // From the next frame on it is in every state, however long the step.
        for t in [1.25, 2.0, 1e6, 1e12] {
            let y = tick(block, &inputs(block, 0.5), &mut region, t);
            assert_eq!(real(&y).to_bits(), CANONICAL_NAN, "{mode:?} at {t}");
            assert_eq!(
                region[..error],
                vec![CANONICAL_NAN; error],
                "{mode:?} at {t}"
            );
        }
    }
}

#[test]
fn an_infinite_error_shows_a_limit_and_leaves_no_finite_state() {
    for (e, limit) in [(f64::INFINITY, 100.0f64), (f64::NEG_INFINITY, -100.0)] {
        let block = Pid {
            config: unit_config(SimpleController::Pid),
        };
        let steps = [
            (0.0, 1.0, 0.0),
            (1.0, e, 0.0),
            (2.0, 1.0, 0.0),
            (3.0, 1.0, 0.0),
        ];
        let (trace, region) = drive_pid(&block, &steps);
        assert_trace_bits(
            &trace,
            &[
                1.0f64.to_bits(),
                limit.to_bits(),
                CANONICAL_NAN,
                CANONICAL_NAN,
            ],
        );
        assert_eq!(region[..], [CANONICAL_NAN, e.to_bits(), 1.0f64.to_bits()]);
        // A PD has no integral: its derivative term is infinite against the error, so the output is
        // the other limit from then on.
        let block = Pid {
            config: unit_config(SimpleController::Pd),
        };
        let (trace, region) = drive_pid(&block, &steps);
        assert_trace_bits(&trace, &[1.0, limit, -limit, -limit].map(f64::to_bits));
        assert_eq!(region[..], [e.to_bits(), 1.0f64.to_bits()]);
        // An infinity held against the same infinity in the filter: the canonical NaN.
        let steps = [
            (0.0, 1.0, 0.0),
            (1.0, e, 0.0),
            (2.0, -e, 0.0),
            (3.0, 1.0, 0.0),
        ];
        let (_, region) = drive_pid(&block, &steps);
        assert_eq!(region[0], CANONICAL_NAN);
    }
}

#[test]
fn a_reset_clears_a_nan_integral_but_not_a_nan_filter_state() {
    let run = |mode, e: f64| {
        let block = PidWithReset {
            config: unit_config(mode),
        };
        let mut region = init_region(&block);
        let steps = [
            (0.0, 1.0, false),
            (1.0, e, false),
            (2.0, 1.0, false),
            (3.0, 1.0, true),
            (4.0, 1.0, true),
        ];
        let trace: Vec<Value> = steps
            .iter()
            .map(|&(t, e, trigger)| {
                tick(&block, &pid_reset_inputs(e, 0.0, trigger), &mut region, t)
            })
            .collect();
        (trace, region)
    };
    for e in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        // PI: the reset frame emits y_reset, and the integral goes on from there.
        let (trace, _) = run(SimpleController::Pi, e);
        assert_trace_bits(
            &trace[2..],
            &[CANONICAL_NAN, 5.0f64.to_bits(), 6.0f64.to_bits()],
        );
        // PID: upstream reinitialises the integral alone. The derivative term stays non-finite, so
        // no reset gives an output again.
        let (trace, region) = run(SimpleController::Pid, e);
        assert_trace_bits(&trace[2..], &[CANONICAL_NAN; 3]);
        assert_eq!(region[INTEGRAL], CANONICAL_NAN);
        assert!(!state(&region, FILTER).is_finite());
    }
}

#[test]
fn a_reset_discards_the_interval_that_ends_at_it() {
    let block = PidWithReset {
        config: unit_config(SimpleController::Pi),
    };
    let after_reset = |held: f64| {
        let mut region = init_region(&block);
        tick(
            &block,
            &pid_reset_inputs(held, 0.0, false),
            &mut region,
            0.0,
        );
        let y = tick(&block, &pid_reset_inputs(2.0, 0.0, true), &mut region, 1.0);
        assert_eq!(real(&y), 5.0, "held {held:e}");
        region
    };
    // The error held before the event leaves no trace, a NaN included.
    let words = [3.0f64.to_bits(), 2.0f64.to_bits(), 1];
    for held in [1.0, -60.0, 1e308, f64::NAN, f64::INFINITY] {
        assert_eq!(after_reset(held)[..], words, "held {held:e}");
    }
}

#[test]
fn a_reset_at_a_repeated_time_starts_the_next_interval_from_its_value() {
    let block = PidWithReset {
        config: unit_config(SimpleController::Pid),
    };
    let mut region = init_region(&block);
    tick(&block, &pid_reset_inputs(1.0, 0.0, false), &mut region, 0.0);
    tick(&block, &pid_reset_inputs(3.0, 0.0, false), &mut region, 1.0);
    let before = region.to_vec();
    let y = tick(&block, &pid_reset_inputs(3.0, 0.0, true), &mut region, 1.0);
    assert_eq!(real(&y), 5.0);
    // P = 3, xD = 1, D = 2: the integral becomes 0 and no other state moves.
    assert_eq!(region[INTEGRAL], 0.0f64.to_bits());
    assert_eq!(region[FILTER], before[FILTER]);
    let y = tick(&block, &pid_reset_inputs(3.0, 0.0, true), &mut region, 2.0);
    let e1 = core::f64::consts::E.recip();
    assert_near(real(&y), 3.0 + 2.0 * e1 + 3.0, 8.0);
}

#[test]
fn one_interval_equals_the_same_interval_in_parts_with_the_error_held() {
    // From above the upper limit through it, across to the lower one and back: PID, k = 1,
    // Ti = 20 s, Td = 10 s, Ni = 1, Nd = 10, limits 0 and 1, an error of 1 held for 64 s.
    let config = ControllerConfig {
        controller_type: SimpleController::Pid,
        ti: 20.0,
        td: 10.0,
        ni: 1.0,
        nd: 10.0,
        ..ControllerConfig::default()
    };
    let block = Pid { config };
    let start = [-2.8f64, 0.7, 1.0].map(f64::to_bits).to_vec();
    let last = |cuts: &[f64]| {
        let mut region = Region::after(start.clone(), 0.0);
        for &t in cuts {
            tick(&block, &pid_inputs(1.0, 0.0), &mut region, t);
        }
        let y = tick(&block, &pid_inputs(0.25, 0.0), &mut region, 64.0);
        (real(&y), state(&region, INTEGRAL), state(&region, FILTER))
    };
    let whole = last(&[]);
    for cuts in [
        &[1.0][..],
        &[1e-9],
        &[63.999_999],
        &[0.3, 1.1, 1.1, 5.6, 40.9],
    ] {
        let parts = last(cuts);
        assert_near(parts.0, whole.0, 8.0);
        assert_near(parts.1, whole.1, 8.0);
        assert_near(parts.2, whole.2, 1.0);
    }
}

#[test]
fn a_region_copied_between_frames_continues_bit_for_bit() {
    // What a snapshot between two frames carries: the words and the accepted time. The steps reach
    // both limits, repeat a time and reset.
    let block = PidWithReset {
        config: ControllerConfig {
            controller_type: SimpleController::Pid,
            y_reset: 0.4,
            ..ControllerConfig::default()
        },
    };
    let steps = [
        (0.0, 0.2, false),
        (0.3, 0.4, false),
        (0.3, -0.7, false),
        (0.7, 0.9, true),
        (1.1, 0.5, true),
        (1.8, -3.0, false),
        (17.0, 0.1, true),
        (17.1, 0.1, true),
    ];
    let run = |region: &mut Region, from: usize| -> Vec<Value> {
        steps[from..]
            .iter()
            .map(|&(t, e, trigger)| tick(&block, &pid_reset_inputs(e, 0.0, trigger), region, t))
            .collect()
    };
    let mut end = init_region(&block);
    let trace = run(&mut end, 0);
    for cut in 1..steps.len() {
        let mut before = init_region(&block);
        for &(t, e, trigger) in &steps[..cut] {
            tick(&block, &pid_reset_inputs(e, 0.0, trigger), &mut before, t);
        }
        let mut region = Region::after(before.to_vec(), before.time());
        for (y, want) in run(&mut region, cut).iter().zip(&trace[cut..]) {
            assert!(y.bit_eq(want), "cut at frame {cut}");
        }
        assert_eq!(region, end, "cut at frame {cut}");
    }
}

#[test]
fn each_pass_writes_its_own_words() {
    let block = PidWithReset {
        config: unit_config(SimpleController::Pid),
    };
    let mut region = init_region(&block);
    tick(&block, &pid_reset_inputs(1.0, 0.0, false), &mut region, 0.0);
    tick(&block, &pid_reset_inputs(3.0, 0.0, false), &mut region, 0.0);
    let cx = region.ctx(2.0, &NoopDiagnostics);
    let mut words = region.to_vec();
    // The advance moves the two states from the held error, and nothing else: xI = 3*2.
    block.advance_state(&cx, &mut words);
    assert_eq!(words[INTEGRAL], 6.0f64.to_bits());
    let filter = f64::from_bits(words[FILTER]);
    let e2 = 1.0 / (core::f64::consts::E * core::f64::consts::E);
    assert_near(filter, 3.0 - 2.0 * e2, 3.0);
    assert_eq!(words[HELD_ERROR..], [3.0f64.to_bits(), 0]);
    // The update writes the integral of a reset and the trigger.
    let advanced = words.clone();
    block.update_state(&cx, &pid_reset_inputs(8.0, 0.0, false), &mut words);
    assert_eq!(words, advanced);
    block.update_state(&cx, &pid_reset_inputs(8.0, 0.0, true), &mut words);
    assert_near(
        f64::from_bits(words[INTEGRAL]),
        5.0 - (8.0 + (8.0 - filter)),
        16.0,
    );
    assert_eq!(words[FILTER..], [filter.to_bits(), 3.0f64.to_bits(), 1]);
    // The commit writes the held error alone.
    let updated = words.clone();
    block.commit_state(&cx, &pid_reset_inputs(8.0, 0.5, true), &mut words);
    assert_eq!(words[HELD_ERROR], 7.5f64.to_bits());
    words[HELD_ERROR] = updated[HELD_ERROR];
    assert_eq!(words, updated);
}
