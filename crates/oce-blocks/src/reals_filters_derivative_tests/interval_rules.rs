//! The rules of `docs/design/block-wise-hold.md` §1 and §2 on `CDL.Reals.Derivative`: what the
//! first frame, a zero step, a changed time constant and a non-finite held value do to each state
//! word, and one interval against the same interval in parts. A value is exact in binary64 or the
//! double nearest a closed form in `e`, by script (90 digits).

use oce_model::Value;

use super::{
    CANONICAL_NAN, assert_near, assert_real_bits, assert_trace_bits, derivative_drive,
    derivative_emit, derivative_inputs, derivative_tick, init_region,
};
use crate::held_input_test_support::units_of;
use crate::tests::clocked_region::Region;
use crate::{Block, Derivative, NoopDiagnostics};

/// A NaN with its sign set and a payload.
const PAYLOAD_NAN: u64 = 0xfff8_0000_dead_beef;
/// The state words: the filter state, the warn latch, the held `u` and the held `T_nonZero`.
const X: usize = 0;
const T_WARNED: usize = 1;
const HELD_U: usize = 2;
const HELD_T: usize = 3;
/// `100*eps`, the floor of the time constant.
const T_FLOOR: f64 = 1e-13;

fn real(value: &Value) -> f64 {
    match value {
        Value::Real(y) => *y,
        other => panic!("expected a Real, got {other:?}"),
    }
}

fn state(region: &Region) -> f64 {
    f64::from_bits(region[X])
}

#[test]
fn the_first_frame_seeds_the_state_and_holds_its_inputs() {
    // x = u - T*y_start/k = 3 - 4*0.5/2 = 2, and y = (2/4)*(3-2) = y_start, from any start time.
    for start in [-7.5, 0.0, 1.7e9] {
        let block = Derivative { y_start: 0.5 };
        let mut region = init_region(&block);
        assert_eq!(region[..], [0; 4]);
        let y = derivative_tick(&block, &mut region, start, 2.0, 4.0, 3.0);
        assert_real_bits(&y, 0.5f64.to_bits());
        assert_eq!(
            region[..],
            [2.0f64.to_bits(), 0, 3.0f64.to_bits(), 4.0f64.to_bits()],
            "from {start}"
        );
    }
}

#[test]
fn a_step_shows_at_its_own_frame_and_then_decays_with_the_time_since() {
    // A step of 3 at t = 1 with k = 2, T = 2: y = 3, then 3 e^-(t-1)/2, whatever the frames are.
    let block = Derivative { y_start: 0.0 };
    for at in [2.0, 5.0] {
        let steps = [
            (0.0, 2.0, 2.0, 1.0),
            (1.0, 2.0, 2.0, 4.0),
            (at, 2.0, 2.0, 4.0),
        ];
        let (trace, _) = derivative_drive(&block, &steps);
        assert_trace_bits(&trace[..2], &[0.0, 3.0].map(f64::to_bits));
        // 3 e^-0.5 and 3 e^-2.
        let want = if at == 2.0 {
            1.819_591_979_137_900_3
        } else {
            0.406_005_849_709_838_05
        };
        assert_near(&trace[2], want);
    }
}

#[test]
fn an_interval_takes_the_time_constant_and_the_input_of_the_frame_that_starts_it() {
    // T goes from 1 to 1000 at t = 2. Over (1, 2] the filter runs at T = 1, so x(2) = 1 - e^-1
    // and y(2) = e^-1/1000. Over (2, 3] it runs at 1000, and y(3), at T = 1 again, is
    // e^-1 e^-0.001. The u of -50 at t = 3 moves only the output there: y(3) = that - 51.
    let block = Derivative { y_start: 0.0 };
    let steps = [
        (0.0, 1.0, 1.0, 0.0),
        (1.0, 1.0, 1.0, 1.0),
        (2.0, 1.0, 1000.0, 1.0),
    ];
    let (trace, region) = derivative_drive(&block, &steps);
    assert_real_bits(&trace[1], 1.0f64.to_bits());
    assert_near(&trace[2], 0.000_367_879_441_171_442_3);
    assert_eq!(region[HELD_T], 1000.0f64.to_bits());
    let y = derivative_emit(&block, &region, 3.0, 1.0, 1.0, 1.0);
    assert_near(&y, 0.367_511_745_608_693_54);
    let y = derivative_emit(&block, &region, 3.0, 1.0, 1.0, -50.0);
    assert_near(&y, 0.367_511_745_608_693_54 - 51.0);
}

#[test]
fn a_zero_step_keeps_the_state_and_replaces_the_held_inputs() {
    // A state no step could keep by adding a zero to it: u = -0.0 with y_start = 0 seeds -0.0.
    let block = Derivative { y_start: 0.0 };
    let mut region = init_region(&block);
    derivative_tick(&block, &mut region, 0.0, 1.0, 1.0, -0.0);
    assert_eq!(region[X], (-0.0f64).to_bits());
    for (t, t_const, u) in [(0.0, 3.0, 5.0), (-0.0, 0.5, -7.0), (0.0, 1.0, 1.0)] {
        let y = derivative_tick(&block, &mut region, t, 1.0, t_const, u);
        assert_real_bits(&y, ((1.0 / t_const) * u).to_bits());
        assert_eq!(
            region[..],
            [(-0.0f64).to_bits(), 0, u.to_bits(), t_const.to_bits()]
        );
    }
    // The next interval takes the last inputs given at its start: x = 1 - e^-1, so with u = 1
    // still the output is e^-1.
    let y = derivative_emit(&block, &region, 1.0, 1.0, 1.0, 1.0);
    assert_near(&y, 0.367_879_441_171_442_33);
}

#[test]
fn a_nan_input_stays_in_the_state_and_an_earlier_replacement_keeps_it_out() {
    let block = Derivative { y_start: 0.0 };
    let mut region = init_region(&block);
    derivative_tick(&block, &mut region, 0.0, 1.0, 1.0, 2.0);
    // The frame that supplies it: the output shows it, the state does not hold it yet.
    let y = derivative_tick(
        &block,
        &mut region,
        1.0,
        1.0,
        1.0,
        f64::from_bits(PAYLOAD_NAN),
    );
    assert_eq!(real(&y).to_bits(), CANONICAL_NAN);
    assert_eq!(
        (region[X], region[HELD_U]),
        (2.0f64.to_bits(), CANONICAL_NAN)
    );
    let replaced = region.clone();
    // From the next frame on it is in the state, however long the step.
    for t in [1.5, 2.0, 1e6, 1e12] {
        let y = derivative_tick(&block, &mut region, t, 1.0, 1.0, 2.0);
        assert_eq!(real(&y).to_bits(), CANONICAL_NAN, "at {t}");
        assert_eq!(
            (region[X], region[HELD_U]),
            (CANONICAL_NAN, 2.0f64.to_bits())
        );
    }
    // A frame at the same time as the bad one takes it back.
    let mut region = replaced;
    derivative_tick(&block, &mut region, 1.0, 1.0, 1.0, 2.0);
    let y = derivative_tick(&block, &mut region, 9.0, 1.0, 1.0, 2.0);
    assert_real_bits(&y, 0.0f64.to_bits());
    assert_eq!(region[X], 2.0f64.to_bits());
}

#[test]
fn an_infinite_state_ends_at_a_complete_decay_and_turns_nan_before_one() {
    let block = Derivative { y_start: 0.0 };
    let steps = [
        (0.0, 1.0, 1.0, 0.0),
        (1.0, 1.0, 1.0, f64::NEG_INFINITY),
        (2.0, 1.0, 1.0, 5.0),
    ];
    let (trace, region) = derivative_drive(&block, &steps);
    assert_trace_bits(
        &trace,
        &[0.0, f64::NEG_INFINITY, f64::INFINITY].map(f64::to_bits),
    );
    assert_eq!(region[X], f64::NEG_INFINITY.to_bits());
    // Forty time constants round to a complete decay: the state is the held 5 again.
    let y = derivative_emit(&block, &region, 42.0, 1.0, 1.0, 6.0);
    assert_real_bits(&y, 1.0f64.to_bits());
    // One does not: -inf + inf*g is a NaN.
    let y = derivative_emit(&block, &region, 3.0, 1.0, 1.0, 6.0);
    assert_eq!(real(&y).to_bits(), CANONICAL_NAN);
}

#[test]
fn the_held_time_constant_is_the_floored_one() {
    let block = Derivative { y_start: 0.0 };
    for (t_const, held) in [
        (2.0, 2.0),
        (T_FLOOR, T_FLOOR),
        (0.0, T_FLOOR),
        (-3.0, T_FLOOR),
        (f64::from_bits(PAYLOAD_NAN), T_FLOOR),
        (f64::NEG_INFINITY, T_FLOOR),
        (f64::INFINITY, f64::INFINITY),
    ] {
        let mut region = init_region(&block);
        derivative_tick(&block, &mut region, 0.0, 1.0, 1.0, 0.0);
        derivative_tick(&block, &mut region, 1.0, 1.0, t_const, 8.0);
        assert_eq!(region[HELD_T], held.to_bits(), "{t_const}");
        assert_eq!(
            region[T_WARNED],
            u64::from(t_const.is_nan() || t_const < T_FLOOR)
        );
        assert!(block.validate_state(&region, 1.0, 1.0).is_ok(), "{t_const}");
    }
}

#[test]
fn a_distance_past_the_largest_double_keeps_the_state_finite() {
    // u goes from -1.7e308 to 1.7e308: `u - x` overflows. After one time constant the state is
    // 1.7e308*(1 - 2 e^-1).
    let block = Derivative { y_start: 0.0 };
    let steps = [
        (0.0, 1.0, 1.0, -1.7e308),
        (1.0, 1.0, 1.0, 1.7e308),
        (2.0, 1.0, 1.0, 1.7e308),
    ];
    let (trace, region) = derivative_drive(&block, &steps);
    assert_real_bits(&trace[1], f64::INFINITY.to_bits());
    let units = units_of(1.7e308, state(&region), 4.492_099_000_170_961e307);
    assert!(units <= 9.0, "{:e}: {units}", state(&region));
}

#[test]
fn the_shortest_and_the_longest_steps_stay_on_the_response() {
    let block = Derivative { y_start: 0.0 };
    let start = [(0.0, 1.0, 1.0, 0.0), (0.0, 1.0, 1.0, 8.0)];
    let state_at = |t: f64, t_const: f64| {
        let mut steps = start.to_vec();
        steps[1].2 = t_const;
        steps.push((t, 1.0, t_const, 8.0));
        state(&derivative_drive(&block, &steps).1)
    };
    // For a step far below the time constant the state moves by 8*h/T, to the last digit.
    assert_eq!(state_at(1e-300, 1.0), 8e-300);
    assert_eq!(state_at(5e-324, 1.0), 4e-323);
    // Past about 37 time constants it is the input, also where h/T overflows.
    assert_eq!(state_at(38.0, 1.0), 8.0);
    assert_eq!(state_at(1e300, T_FLOOR), 8.0);
}

#[test]
fn one_interval_equals_the_same_interval_in_parts_with_the_inputs_held() {
    let block = Derivative { y_start: 0.0 };
    let last = |cuts: &[f64]| {
        let mut steps = vec![(0.0, 2.0, 1.5, 0.0), (0.0, 2.0, 1.5, 3.0)];
        steps.extend(cuts.iter().map(|&t| (t, 2.0, 1.5, 3.0)));
        steps.push((2.0, 2.0, 1.5, 7.0));
        let (trace, region) = derivative_drive(&block, &steps);
        (real(trace.last().unwrap()), state(&region))
    };
    let (_, whole) = last(&[]);
    // Each cut adds at most the 30 units of two parts of `held_input_split_tests.rs`.
    for cuts in [&[1.0][..], &[0.1, 1.9], &[0.3, 0.6, 0.9, 1.2, 1.5]] {
        let units = units_of(3.0, last(cuts).1, whole);
        assert!(units <= 30.0 * cuts.len() as f64, "{cuts:?}: {units}");
    }
    // A repeated time is no part at all.
    assert_eq!(last(&[2.0]), last(&[]));
}

#[test]
fn a_region_copied_between_frames_continues_bit_for_bit() {
    // What a snapshot between two frames carries: the words and the accepted time. Every input
    // moves, one frame floors T and one repeats a time.
    let block = Derivative { y_start: 0.3 };
    let steps = [
        (0.0, 1.0, 0.7, 0.2),
        (0.3, 1.5, 0.4, -1.1),
        (0.3, 1.5, 0.9, 2.3),
        (1.1, 0.0, 0.0, 0.9),
        (1.7, 2.0, 3.0, 0.4),
        (2.9, 2.0, 3.0, 0.1),
        (90.0, 2.0, 0.6, 0.1),
        (90.5, 1.0, 0.6, 0.3),
    ];
    let (trace, end) = derivative_drive(&block, &steps);
    for cut in 1..steps.len() {
        let (_, before) = derivative_drive(&block, &steps[..cut]);
        let mut region = Region::after(before.to_vec(), before.time());
        for (&(t, k, t_const, u), want) in steps[cut..].iter().zip(&trace[cut..]) {
            let y = derivative_tick(&block, &mut region, t, k, t_const, u);
            assert!(y.bit_eq(want), "cut at frame {cut}, at {t}");
        }
        assert_eq!(region, end, "cut at frame {cut}");
    }
}

#[test]
fn the_advance_alone_moves_the_state_and_the_commit_alone_the_held_inputs() {
    let block = Derivative { y_start: 0.0 };
    let mut region = init_region(&block);
    derivative_tick(&block, &mut region, 0.0, 1.0, 0.01, 0.0);
    derivative_tick(&block, &mut region, 0.0, 1.0, 0.01, 6.0);
    let mut words = region.to_vec();
    let cx = region.ctx(1.0, &NoopDiagnostics);
    block.advance_state(&cx, &mut words);
    let held = [6.0f64.to_bits(), 0.01f64.to_bits()];
    assert_eq!(words, [6.0f64.to_bits(), 0, held[0], held[1]]);
    // The update writes the warn latch only.
    let inputs = derivative_inputs(1.0, 0.0, 9.0);
    block.update_state(&cx, &inputs, &mut words);
    assert_eq!(words, [6.0f64.to_bits(), 1, held[0], held[1]]);
    block.commit_state(&cx, &inputs, &mut words);
    assert_eq!(
        words,
        [6.0f64.to_bits(), 1, 9.0f64.to_bits(), T_FLOOR.to_bits()]
    );
}
