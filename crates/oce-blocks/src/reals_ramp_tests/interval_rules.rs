//! The rules of `docs/design/block-wise-hold.md` §1 and §2 on `CDL.Reals.Ramp`: what the first
//! frame, a zero step, a change of `active` and a non-finite held value do to each state word, and
//! one interval against the same interval in parts. Straight-line values are exact in binary64;
//! the others are the doubles nearest the continuous solution, by script (90 digits).

use oce_model::Value;

use super::{assert_trace_bits, drive, init_region, inputs, tick};
use crate::held_input_test_support::units_of;
use crate::tests::clocked_region::Region;
use crate::{Block, NoopDiagnostics, Ramp};

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
/// A NaN with its sign set and a payload.
const PAYLOAD_NAN: u64 = 0xfff8_0000_dead_beef;
/// The state words: the internal value, the previous (and held) `active` and the held `u`.
const Y_INTERNAL: usize = 0;
const ACTIVE: usize = 1;
const HELD_U: usize = 2;

const RAMP: Ramp = Ramp {
    raising_slew_rate: 2.0,
    falling_slew_rate: -3.0,
    td: 0.5,
};

fn real(value: &Value) -> f64 {
    match value {
        Value::Real(y) => *y,
        other => panic!("expected a Real, got {other:?}"),
    }
}

#[test]
fn the_first_frame_emits_and_holds_its_input_whether_active_or_not() {
    for start in [-7.5, 0.0, 1.7e9] {
        for active in [false, true] {
            let mut region = init_region(&RAMP);
            assert_eq!(region[..], [0; 3]);
            let y = tick(&RAMP, &mut region, start, 41.5, active);
            assert!(y.bit_eq(&Value::Real(41.5)));
            let u = 41.5f64.to_bits();
            assert_eq!(region[..], [u, u64::from(active), u], "from {start}");
        }
    }
}

#[test]
fn an_interval_takes_the_active_and_the_input_of_the_frame_that_starts_it() {
    // The first interval starts inactive and ends as `active` rises: nothing moves, and the
    // output is the reset value. The next one starts active: up at 2 toward the 100 of its start.
    // The one after starts active with 100 and ends inactive: the output is `u`, the internal
    // value has moved. The last starts inactive.
    let steps = [
        (0.0, 50.0, false),
        (1.0, 4.0, true),
        (1.0, 100.0, true),
        (2.0, 100.0, true),
        (3.0, 1.0, false),
        (4.0, 2.0, false),
    ];
    let mut region = init_region(&RAMP);
    let internal: Vec<f64> = steps
        .iter()
        .map(|&(t, u, active)| {
            tick(&RAMP, &mut region, t, u, active);
            f64::from_bits(region[Y_INTERNAL])
        })
        .collect();
    assert_eq!(internal, [50.0, 4.0, 4.0, 6.0, 8.0, 8.0]);
    let (trace, _) = drive(&RAMP, &steps);
    assert_trace_bits(&trace, &[50.0, 4.0, 4.0, 6.0, 1.0, 2.0].map(f64::to_bits));
}

#[test]
fn the_switch_from_the_rate_to_the_lag_is_taken_at_its_own_instant() {
    // Up to 2 at 1 per second, Td = 1: the rate ends 1 below, at 1 s; then 2 - e^-1 at 2 s.
    let ramp = Ramp {
        raising_slew_rate: 1.0,
        falling_slew_rate: -2.0,
        td: 1.0,
    };
    for (h, want) in [(1.0, 1.0), (2.0, 1.632_120_558_828_557_7)] {
        let (trace, _) = drive(&ramp, &[(0.0, 0.0, true), (0.0, 2.0, true), (h, 9.0, true)]);
        let units = units_of(2.0, real(&trace[2]), want);
        assert!(units <= 13.0, "{trace:?}: {units}");
    }
    // A long frame ends at the input itself.
    let (trace, _) = drive(
        &ramp,
        &[(0.0, 0.1, true), (0.0, -21.3, true), (1e9, 0.0, true)],
    );
    assert!(trace[2].bit_eq(&Value::Real(-21.3)));
}

#[test]
fn a_zero_step_keeps_the_internal_value_and_replaces_the_held_inputs() {
    let mut region = init_region(&RAMP);
    // An internal value that no step could keep by adding a zero to it: `-0.0`.
    tick(&RAMP, &mut region, 0.0, -0.0, true);
    for (t, u) in [(0.0, 5.0), (-0.0, -9.0), (0.0, 10.0)] {
        let y = tick(&RAMP, &mut region, t, u, true);
        assert!(y.bit_eq(&Value::Real(-0.0)), "{y:?}");
        assert_eq!(region[..], [(-0.0f64).to_bits(), 1, u.to_bits()]);
    }
    let y = tick(&RAMP, &mut region, 1.0, -9.0, true);
    assert!(y.bit_eq(&Value::Real(2.0)), "{y:?}");
    // `active` can fall and rise at one time: the rise reinitialises, with no interval between.
    tick(&RAMP, &mut region, 1.0, 30.0, false);
    assert_eq!(region[..], [2.0f64.to_bits(), 0, 30.0f64.to_bits()]);
    let y = tick(&RAMP, &mut region, 1.0, 40.0, true);
    assert!(y.bit_eq(&Value::Real(40.0)), "{y:?}");
    assert_eq!(region[..], [40.0f64.to_bits(), 1, 40.0f64.to_bits()]);
}

#[test]
fn a_nan_input_stays_until_active_next_rises() {
    let mut region = init_region(&RAMP);
    tick(&RAMP, &mut region, 0.0, 1.0, true);
    // The frame that supplies it still emits the internal value up to its own time.
    let y = tick(&RAMP, &mut region, 1.0, f64::from_bits(PAYLOAD_NAN), true);
    assert!(y.bit_eq(&Value::Real(1.0)), "{y:?}");
    assert_eq!(region[..], [1.0f64.to_bits(), 1, CANONICAL_NAN]);
    // From the next frame on it is the output, however long the step.
    for t in [1.25, 2.0, 1e6, 1e12] {
        let y = tick(&RAMP, &mut region, t, 5.0, true);
        assert_eq!(real(&y).to_bits(), CANONICAL_NAN, "at {t}");
        assert_eq!(region[..], [CANONICAL_NAN, 1, 5.0f64.to_bits()], "at {t}");
    }
    // Inactive, the block passes `u` through and the internal value keeps the NaN.
    for t in [2e12, 3e12] {
        let y = tick(&RAMP, &mut region, t, 6.0, false);
        assert!(y.bit_eq(&Value::Real(6.0)), "{y:?}");
        assert_eq!(region[Y_INTERNAL], CANONICAL_NAN);
    }
    // The next rising `active` reinitialises it from that frame's `u`.
    let y = tick(&RAMP, &mut region, 4e12, 7.0, true);
    assert!(y.bit_eq(&Value::Real(7.0)), "{y:?}");
    tick(&RAMP, &mut region, 4e12, 70.0, true);
    let y = tick(&RAMP, &mut region, 4e12 + 1.0, 70.0, true);
    assert!(y.bit_eq(&Value::Real(9.0)), "{y:?}");
}

#[test]
fn a_nan_input_that_never_starts_an_active_interval_leaves_no_trace() {
    // While `active` is false.
    let steps = [
        (0.0, 1.0, false),
        (1.0, f64::from_bits(PAYLOAD_NAN), false),
        (2.0, 3.0, true),
        (3.0, 3.0, true),
    ];
    let (trace, _) = drive(&RAMP, &steps);
    assert_trace_bits(
        &trace,
        &[
            1.0f64.to_bits(),
            CANONICAL_NAN,
            3.0f64.to_bits(),
            3.0f64.to_bits(),
        ],
    );
    // And at a time that a second frame repeats with a finite value.
    let steps = [
        (0.0, 1.0, true),
        (0.0, f64::NAN, true),
        (0.0, 9.0, true),
        (1.0, 9.0, true),
    ];
    let (trace, _) = drive(&RAMP, &steps);
    assert_trace_bits(&trace, &[1.0, 1.0, 1.0, 3.0].map(f64::to_bits));
}

#[test]
fn a_nan_input_that_starts_the_internal_value_outlasts_a_repeated_time() {
    // At the first frame, and where `active` rises: the internal value is that frame's `u`.
    let five = [(1.0, 5.0, true), (2.0, 5.0, true), (100.0, 5.0, true)];
    for start in [
        vec![(1.0, f64::NAN, true)],
        vec![(0.0, 1.0, false), (1.0, f64::NAN, true)],
    ] {
        let steps = [&start[..], &five].concat();
        let (trace, region) = drive(&RAMP, &steps);
        assert_trace_bits(&trace[start.len() - 1..], &[CANONICAL_NAN; 4]);
        assert_eq!(region[..], [CANONICAL_NAN, 1, 5.0f64.to_bits()]);
    }
}

#[test]
fn an_infinite_value_held_against_the_same_infinity_stores_the_canonical_nan() {
    // The advance computes `inf - inf`. x86_64 gives that new NaN a set sign bit and aarch64 does
    // not, so only on x86_64 does this test see an advance that stores the NaN as computed.
    for u in [f64::INFINITY, f64::NEG_INFINITY] {
        let (trace, region) = drive(&RAMP, &[(0.0, u, true), (1.0, u, true)]);
        assert_trace_bits(&trace, &[u.to_bits(), CANONICAL_NAN]);
        assert_eq!(region[..], [CANONICAL_NAN, 1, u.to_bits()]);
    }
}

#[test]
fn a_time_constant_down_to_the_source_bound_is_used_as_given() {
    // `Td = 1e-14` lies above the source's limit of 1e-15, and is not raised to the 1e-13 that
    // `Derivative` floors its own time constant at. The band is `Td` times the rate, 10, so a step of 1 is all lag: 1 - e^-1 after one `Td`.
    let ramp = Ramp {
        raising_slew_rate: 1e15,
        falling_slew_rate: -1e15,
        td: 1e-14,
    };
    let steps = [(0.0, 0.0, true), (0.0, 1.0, true), (1e-14, 1.0, true)];
    let (trace, _) = drive(&ramp, &steps);
    let units = units_of(1.0, real(&trace[2]), 0.632_120_558_828_557_7);
    assert!(units <= 13.0, "{trace:?}: {units}");
}

#[test]
fn one_interval_equals_the_same_interval_in_parts_with_the_inputs_held() {
    let last = |cuts: &[f64], end: f64| {
        let mut steps = vec![(0.0, 0.0, true), (0.0, 4.0, true)];
        steps.extend(cuts.iter().map(|&t| (t, 4.0, true)));
        steps.push((end, -1.0, true));
        real(drive(&RAMP, &steps).0.last().unwrap())
    };
    // Up to 4 at 2 per second with a band of 1: straight up to 1.5 s, exact on this grid.
    assert_eq!(last(&[], 1.5), 3.0);
    assert_eq!(last(&[0.25, 0.25, 1.0], 1.5), 3.0);
    // Past the switch each cut adds at most the 42 units of `held_input_split_tests.rs`.
    for cuts in [&[1.0][..], &[1.5], &[1.75], &[0.3, 1.1, 1.6, 1.9]] {
        let units = units_of(4.0, last(cuts, 2.0), last(&[], 2.0));
        assert!(units <= 42.0 * cuts.len() as f64, "{cuts:?}: {units}");
    }
}

#[test]
fn a_region_copied_between_frames_continues_bit_for_bit() {
    // What a snapshot between two frames carries: the words and the accepted time. `active` rises
    // and falls, a time repeats, and the steps end on both sides of the switch.
    let ramp = Ramp {
        raising_slew_rate: 1.0 / 3.0,
        falling_slew_rate: -0.7,
        td: 0.9,
    };
    let steps = [
        (0.0, 0.7, true),
        (0.3, 4.1, true),
        (0.3, 2.3, true),
        (1.1, 0.9, false),
        (2.7, 0.4, true),
        (2.9, -6.0, true),
        (17.0, -6.1, true),
        (18.0, 0.0, false),
        (18.5, 0.2, false),
    ];
    let (trace, end) = drive(&ramp, &steps);
    for cut in 1..steps.len() {
        let (_, before) = drive(&ramp, &steps[..cut]);
        let mut region = Region::after(before.to_vec(), before.time());
        for (&(t, u, active), want) in steps[cut..].iter().zip(&trace[cut..]) {
            let y = tick(&ramp, &mut region, t, u, active);
            assert!(y.bit_eq(want), "cut at frame {cut}, at {t}");
        }
        assert_eq!(region, end, "cut at frame {cut}");
    }
}

#[test]
fn each_pass_writes_its_own_words() {
    let mut region = init_region(&RAMP);
    tick(&RAMP, &mut region, 0.0, 1.0, true);
    tick(&RAMP, &mut region, 0.0, 50.0, true);
    let cx = region.ctx(1.5, &NoopDiagnostics);
    // The advance reads the held words and moves the internal value alone: 1 + 2*1.5.
    let mut words = region.to_vec();
    RAMP.advance_state(&cx, &mut words);
    assert_eq!(words, [4.0f64.to_bits(), 1, 50.0f64.to_bits()]);
    // The update writes `active`, and the internal value only where it rises.
    RAMP.update_state(&cx, &inputs(8.0, false), &mut words);
    assert_eq!(words, [4.0f64.to_bits(), 0, 50.0f64.to_bits()]);
    RAMP.commit_state(&cx, &inputs(8.0, false), &mut words);
    assert_eq!(words, [4.0f64.to_bits(), 0, 8.0f64.to_bits()]);
    // Held inactive, the advance moves nothing.
    RAMP.advance_state(&cx, &mut words);
    assert_eq!(words, [4.0f64.to_bits(), 0, 8.0f64.to_bits()]);
    RAMP.update_state(&cx, &inputs(9.0, true), &mut words);
    assert_eq!(words[ACTIVE], 1);
    assert_eq!(words[Y_INTERNAL], 9.0f64.to_bits());
    assert_eq!(words[HELD_U], 8.0f64.to_bits(), "the commit's to write");
}
