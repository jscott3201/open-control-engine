//! The rules of `docs/design/block-wise-hold.md` §1 on `CDL.Logical.TimerAccumulating`, and the
//! falling-frame rule of its `passed` (§2). The held `u` is a Boolean, so no held value of this
//! class can be a NaN or an infinity: the rules for those have no case here.

use oce_model::Value;

use super::{init_region, run};
use crate::dwell::ulp_for_tests;
use crate::tests::clocked_region::Region;
use crate::{Block, NoopDiagnostics, TimerAccumulating};

/// The state words: the accumulated time, the previous and held `u`, the previous `reset` and
/// `passed`.
const ACC: usize = 0;
const HELD_U: usize = 1;

/// One frame's `(y, passed)`.
fn frame(block: &dyn Block, region: &mut Region, t: f64, u: bool, reset: bool) -> (f64, bool) {
    let inputs = [Value::Boolean(u), Value::Boolean(reset)];
    match region.frame(block, t, &inputs, &NoopDiagnostics)[..] {
        [Value::Real(y), Value::Boolean(passed)] => (y, passed),
        ref other => panic!("expected y and passed, got {other:?}"),
    }
}

/// The `(y, passed)` trace of `(t, u, reset)` frames from the seeded state.
fn trace(threshold: f64, frames: &[(f64, bool, bool)]) -> Vec<(f64, bool)> {
    let block = TimerAccumulating { t: threshold };
    let mut region = init_region(&block);
    frames
        .iter()
        .map(|&(t, u, reset)| frame(&block, &mut region, t, u, reset))
        .collect()
}

#[test]
fn the_first_frame_accumulates_nothing_and_holds_the_input() {
    for start in [-3.0, 0.0, 1.7e9] {
        for u in [false, true] {
            let block = TimerAccumulating { t: 2.0 };
            let mut region = init_region(&block);
            assert_eq!(frame(&block, &mut region, start, u, false), (0.0, false));
            assert_eq!(*region, [0, u64::from(u), 0, 0], "from {start}, u {u}");
        }
    }
}

#[test]
fn an_interval_counts_when_the_input_was_true_at_its_start() {
    // A run from 1 s to 3.5 s: its last interval is counted at the frame where `u` falls, and the
    // interval before the rise is not counted at the frame where it rises.
    let frames = [
        (0.0, false, false),
        (1.0, true, false),
        (3.0, true, false),
        (3.5, false, false),
        (6.0, false, false),
        (7.0, true, false),
        (7.25, false, false),
    ];
    let y: Vec<f64> = trace(100.0, &frames).iter().map(|(y, _)| *y).collect();
    assert_eq!(y, [0.0, 0.0, 2.0, 2.5, 2.5, 2.5, 2.75]);
}

#[test]
fn a_zero_step_keeps_every_word_but_the_held_input() {
    let block = TimerAccumulating { t: 10.0 };
    let mut region = init_region(&block);
    frame(&block, &mut region, 0.0, true, false);
    frame(&block, &mut region, 0.7, true, false);
    let before = region.clone();
    for _ in 0..3 {
        assert_eq!(frame(&block, &mut region, 0.7, true, false), (0.7, false));
        assert_eq!(*region, *before, "every word, bit for bit");
    }
    // A repeated frame that replaces `u`: the interval after it takes the last value given.
    assert_eq!(frame(&block, &mut region, 0.7, false, false), (0.7, false));
    assert_eq!((region[ACC], region[HELD_U]), (before[ACC], 0));
    assert_eq!(frame(&block, &mut region, 2.0, true, false), (0.7, false));
    // `-0.0` after `+0.0` is a zero step too, and keeps the sign of a zero.
    let mut region = Region::after(vec![(-0.0f64).to_bits(), 1, 0, 0], 0.0);
    frame(&block, &mut region, -0.0, true, false);
    assert_eq!(region[ACC], (-0.0f64).to_bits());
}

#[test]
fn a_reset_discards_the_interval_before_it_and_the_next_one_counts() {
    let frames = [
        (0.0, true, false),
        (1.0, true, false),
        (2.0, true, true),
        (2.5, true, true),
        (3.0, false, false),
        // A reset at a repeated time replaces the accumulated time as well.
        (3.0, false, true),
        (4.0, false, false),
    ];
    assert_eq!(
        trace(1.0, &frames),
        [
            (0.0, false),
            (1.0, true),
            (0.0, false),
            (0.5, false),
            (1.0, false),
            (0.0, false),
            (0.0, false),
        ]
    );
}

/// The falling-frame rule on a 1 s run with a 3 s threshold: accumulate `before` seconds, then
/// let `u` fall `last` seconds later. Returns `(y, passed)` at the falling frame, and `passed` a
/// second later and at the next rising edge.
fn fall(before: f64, last: f64) -> ((f64, bool), bool, bool) {
    let block = TimerAccumulating { t: 3.0 };
    let mut region = init_region(&block);
    frame(&block, &mut region, 0.0, true, false);
    let (_, passed) = frame(&block, &mut region, before, true, false);
    assert!(
        !passed,
        "the threshold is not reached before the last interval"
    );
    let t = before + last;
    let at_the_fall = frame(&block, &mut region, t, false, false);
    let after = frame(&block, &mut region, t + 1.0, false, false).1;
    let at_the_next_rise = frame(&block, &mut region, t + 2.0, true, false).1;
    (at_the_fall, after, at_the_next_rise)
}

#[test]
fn a_threshold_crossed_inside_the_last_interval_of_a_run_sets_passed_at_the_fall() {
    // Crossed at 3 s, half a second before the fall: upstream sets `passed` at 3 s, and its
    // `elsewhen not u` keeps it.
    assert_eq!(fall(2.0, 1.5), ((3.5, true), true, true));
    // Not crossed at all: `u` falls half a second short.
    assert_eq!(fall(2.0, 0.5), ((2.5, false), false, false));
}

#[test]
fn a_threshold_reached_at_the_falling_frame_itself_leaves_passed_false_until_the_next_rise() {
    // `TimerAccumulating.mo`: "In the limiting case where the timer value reaches the threshold
    // t and the input u becomes false simultaneously, the output passed remains false". At the
    // next rising `u`, `passed = t <= yAcc` is true.
    assert_eq!(fall(2.0, 1.0), ((3.0, false), false, true));
}

#[test]
fn the_falling_frame_takes_the_dwell_tolerance_on_both_sides_of_the_threshold() {
    // A crossing within the tolerance of the frame is a crossing at the frame: on a clock that
    // rounds, the accumulated time lands on either side of the threshold. At t = 3 s the
    // tolerance is 1e-9 * 3 + 4 ulp(3).
    let tolerance = 3e-9 + 4.0 * ulp_for_tests(3.0);
    for (off, passed) in [
        (-1e-6, false),
        (-0.5 * tolerance, false),
        (0.5 * tolerance, false),
        (0.99 * tolerance, false),
        (1.01 * tolerance, true),
        (1e-6, true),
    ] {
        let ((_, at_the_fall), after, _) = fall(2.0, 1.0 + off);
        assert_eq!((at_the_fall, after), (passed, passed), "off by {off:e}");
    }
    // A run of three 0.1 s frames against 0.3 s, from start times where the summed steps land
    // short of the threshold, on it and past it: `u` falls with the crossing, so `passed` stays
    // false. A frame longer, it is set.
    for start in [0.0, 0.2, 1e6, 1.7e9] {
        for (frames, want) in [(3, false), (4, true)] {
            let block = TimerAccumulating { t: 0.3 };
            let mut region = init_region(&block);
            let mut last = (0.0, false);
            for k in 0..=frames {
                let t = start + f64::from(k) * 0.1;
                // Hold back the frame at the crossing, so that only the fall can set `passed`.
                if k == 3 && frames == 4 {
                    continue;
                }
                last = frame(&block, &mut region, t, k < frames, false);
            }
            assert_eq!(last.1, want, "{frames} frames from {start}: y {}", last.0);
        }
    }
}

#[test]
fn a_nonpositive_threshold_is_passed_from_the_start_and_through_every_fall() {
    for threshold in [0.0, -1.0] {
        let frames = [
            (0.0, false, false),
            (1.0, true, false),
            (1.0, false, false),
            (2.0, true, true),
            (3.0, false, false),
        ];
        assert!(trace(threshold, &frames).iter().all(|(_, passed)| *passed));
    }
}

#[test]
fn one_interval_equals_the_same_interval_in_parts_with_the_input_held() {
    let block = TimerAccumulating { t: 3.0 };
    let end = |times: &[f64]| {
        let mut region = init_region(&block);
        frame(&block, &mut region, 0.0, true, false);
        let mut last = (0.0, false);
        for &t in times {
            last = frame(&block, &mut region, t, t < 4.0, false);
        }
        (last, region)
    };
    // `u` true from 0 s, falling at 4 s: the threshold is crossed at 3 s, inside the whole
    // interval, at a frame, or inside a part.
    let whole = end(&[4.0]);
    assert_eq!(whole.0, (4.0, true));
    for parts in [
        &[1.0, 2.0, 3.0, 4.0][..],
        &[2.5, 3.5, 4.0],
        &[0.125, 2.75, 4.0],
        &[2.0, 2.0, 4.0, 4.0],
    ] {
        assert_eq!(end(parts), whole, "{parts:?}");
    }
}

#[test]
fn a_region_copied_between_frames_continues_bit_for_bit() {
    let block = TimerAccumulating { t: 0.5 };
    let b = Value::Boolean;
    let steps: Vec<(f64, Vec<Value>)> = [
        (0.1, true, false),
        (0.3, true, false),
        (0.45, false, false),
        (0.45, true, false),
        (0.8, false, false),
        (1.1, true, true),
        (1.2, true, false),
    ]
    .iter()
    .map(|&(t, u, reset)| (t, vec![b(u), b(reset)]))
    .collect();
    let (whole, end) = run(&block, &steps);
    for cut in 1..steps.len() {
        let (_, before) = run(&block, &steps[..cut]);
        let mut region = Region::after(before.to_vec(), before.time());
        for ((t, inputs), want) in steps[cut..].iter().zip(&whole[cut..]) {
            let out = region.frame(&block, *t, inputs, &NoopDiagnostics);
            assert!(out.iter().zip(want).all(|(a, b)| a.bit_eq(b)), "cut {cut}");
        }
        assert_eq!(region, end, "cut at frame {cut}");
    }
}
