//! The rules of `docs/design/block-wise-hold.md` §1 and §2 on `CDL.Reals.LimitSlewRate`: what the
//! first frame, a zero step, a switch inside a frame and a non-finite held value do to each state
//! word, and one interval against the same interval in parts. Straight-line values are exact in
//! binary64; the others are the doubles nearest the continuous solution, by script (90 digits).

use super::{assert_near, assert_real_bits, assert_trace_bits, drive, init_region, real, tick};
use crate::held_input_test_support::units_of;
use crate::tests::clocked_region::Region;
use crate::{Block, LimitSlewRate, NoopDiagnostics};

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
/// A NaN with its sign set and a payload.
const PAYLOAD_NAN: u64 = 0xfff8_0000_dead_beef;
/// The state words: the output and the held `u`.
const Y: usize = 0;
const HELD_U: usize = 1;

fn limiter(rising: f64, falling: f64, td: f64) -> LimitSlewRate {
    LimitSlewRate {
        raising_slew_rate: rising,
        falling_slew_rate: falling,
        td,
        enable: true,
    }
}

#[test]
fn the_first_frame_emits_and_holds_its_input() {
    // Whatever time the clock starts at: no interval ends at the first frame.
    for start in [-7.5, 0.0, 1.7e9] {
        let block = limiter(2.0, -3.0, 0.5);
        let mut region = init_region(&block);
        assert_eq!(region[..], [0, 0]);
        let y = tick(&block, &mut region, start, 41.5);
        assert_real_bits(&y, 41.5f64.to_bits());
        assert_eq!(region[..], [41.5f64.to_bits(); 2], "from {start}");
    }
}

#[test]
fn the_switch_from_the_rate_to_the_lag_is_taken_at_its_own_instant() {
    // Up to 2 at 1 per second with Td = 1: the rate ends 1 below, at 1 s, and the lag runs for
    // the second one: 2 - e^-1. Down to -6 at 2 per second: the band is 2, reached after 2 s of
    // the 3, so -6 + 2 e^-1.
    let block = limiter(1.0, -2.0, 1.0);
    let (up, _) = drive(&block, &[(0.0, 0.0), (0.0, 2.0), (2.0, 0.0)]);
    assert_near(real(&up[2]), 1.632_120_558_828_557_7, 2.0);
    let (down, _) = drive(&block, &[(0.0, 0.0), (0.0, -6.0), (3.0, 0.0)]);
    assert_near(real(&down[2]), -5.264_241_117_657_115, 6.0);
    // The instant itself: the state is one band short of the input, exactly.
    let (at_switch, _) = drive(&block, &[(0.0, 0.0), (0.0, 2.0), (1.0, 0.0)]);
    assert_real_bits(&at_switch[2], 1.0f64.to_bits());
}

#[test]
fn a_zero_step_keeps_the_output_and_replaces_the_held_input() {
    let block = limiter(2.0, -3.0, 0.5);
    let mut region = init_region(&block);
    // An output that no step could keep by adding a zero to it: `-0.0`.
    tick(&block, &mut region, 0.0, -0.0);
    for (t, u) in [(0.0, 5.0), (-0.0, -9.0), (0.0, 10.0)] {
        let y = tick(&block, &mut region, t, u);
        assert_real_bits(&y, (-0.0f64).to_bits());
        assert_eq!(region[..], [(-0.0f64).to_bits(), u.to_bits()]);
    }
    // The next interval takes the last input given at its start: up at 2, not down at 3.
    let y = tick(&block, &mut region, 1.0, -9.0);
    assert_real_bits(&y, 2.0f64.to_bits());
}

#[test]
fn a_nan_input_makes_the_output_nan_from_the_next_frame_to_the_end_of_the_run() {
    // The longest steps saturate the lag, which returns the input itself for any other state.
    let block = limiter(2.0, -3.0, 0.5);
    let mut region = init_region(&block);
    tick(&block, &mut region, 0.0, 1.0);
    let y = tick(&block, &mut region, 1.0, f64::from_bits(PAYLOAD_NAN));
    assert_real_bits(&y, 1.0f64.to_bits());
    assert_eq!(region[..], [1.0f64.to_bits(), CANONICAL_NAN]);
    for (t, u) in [
        (1.25, 5.0),
        (2.0, -5.0),
        (2.0, 0.0),
        (1e6, 1.0),
        (1e12, f64::INFINITY),
        (1e13, 1.0),
    ] {
        let y = tick(&block, &mut region, t, u);
        assert_eq!(real(&y).to_bits(), CANONICAL_NAN, "at {t}");
        assert_eq!(region[..], [CANONICAL_NAN, u.to_bits()], "at {t}");
    }

    // At the first frame the output is the NaN itself, and stays.
    let (trace, _) = drive(
        &block,
        &[(0.0, f64::from_bits(PAYLOAD_NAN)), (1.0, 1.0), (1e6, 1.0)],
    );
    assert_trace_bits(&trace, &[CANONICAL_NAN; 3]);
}

#[test]
fn a_repeated_time_keeps_a_nan_input_out_of_the_output_except_at_the_first_frame() {
    let block = limiter(2.0, -3.0, 0.5);
    let steps = [(0.0, 1.0), (1.0, f64::NAN), (1.0, 9.0), (2.0, 9.0)];
    let (trace, region) = drive(&block, &steps);
    assert_trace_bits(&trace, &[1.0, 1.0, 1.0, 3.0].map(f64::to_bits));
    assert_eq!(region[..], [3.0f64.to_bits(), 9.0f64.to_bits()]);

    // The first frame's `u` is the output at once, and a repeated time keeps the output.
    let steps = [(0.0, f64::NAN), (0.0, 5.0), (1.0, 5.0), (100.0, 5.0)];
    let (trace, region) = drive(&block, &steps);
    assert_trace_bits(&trace, &[CANONICAL_NAN; 4]);
    assert_eq!(region[..], [CANONICAL_NAN, 5.0f64.to_bits()]);
}

#[test]
fn an_infinite_output_held_against_the_same_infinity_stores_the_canonical_nan() {
    // The advance computes `inf - inf`. x86_64 gives that new NaN a set sign bit and aarch64 does
    // not, so only on x86_64 does this test see an advance that stores the NaN as computed.
    let block = limiter(2.0, -3.0, 0.5);
    for u in [f64::INFINITY, f64::NEG_INFINITY] {
        let (trace, region) = drive(&block, &[(0.0, u), (1.0, u)]);
        assert_trace_bits(&trace, &[u.to_bits(), CANONICAL_NAN]);
        assert_eq!(region[..], [CANONICAL_NAN, u.to_bits()]);
    }
}

#[test]
fn an_infinite_input_moves_the_output_at_the_finite_rate() {
    let block = limiter(2.0, -3.0, 0.5);
    let steps = [
        (0.0, 0.0),
        (1.0, f64::INFINITY),
        (2.0, 0.0),
        (3.0, f64::NEG_INFINITY),
        (5.0, 0.0),
    ];
    let (trace, _) = drive(&block, &steps);
    assert_trace_bits(&trace[..3], &[0.0, 0.0, 2.0].map(f64::to_bits));
    // Back toward 0 from 2: down at 3 for a sixth of a second to the band of 1.5, then the lag
    // for the rest of it: 1.5 e^(-5/3).
    assert_near(real(&trace[3]), 0.283_313_404_256_342_77, 2.0);
    assert_real_bits(&trace[4], (real(&trace[3]) - 6.0).to_bits());
}

#[test]
fn a_distance_past_the_largest_double_still_gives_the_response() {
    // From -1.7e308 toward 1.7e308 at 1e308 per second, Td = 1: `u - y` overflows. After 1 s the
    // output is on the straight line, and after 4 s past the switch, which is at 2.4 s.
    let block = limiter(1e308, -1e308, 1.0);
    for (h, want) in [
        (1.0, -6.999_999_999_999_999e307),
        (4.0, 1.498_103_482_005_344_6e308),
    ] {
        let (trace, _) = drive(&block, &[(0.0, -1.7e308), (0.0, 1.7e308), (h, 0.0)]);
        assert_near(real(&trace[2]), want, 1.7e308);
    }
}

#[test]
fn the_shortest_and_the_longest_steps_stay_on_the_response() {
    let block = limiter(2.0, -3.0, 0.5);
    // A step whose travel is below the output's last place leaves the output as it was.
    let (trace, _) = drive(
        &block,
        &[(0.0, 1.0), (0.0, 9.0), (5e-324, 9.0), (1e-300, 9.0)],
    );
    assert_trace_bits(&trace, &[1.0f64.to_bits(); 4]);
    // From zero the travel itself is the output.
    let (trace, _) = drive(&block, &[(0.0, 0.0), (0.0, 9.0), (1e-300, 9.0)]);
    assert_real_bits(&trace[2], 2e-300f64.to_bits());
    // A step far past the switch gives the input bit for bit.
    let (trace, _) = drive(&block, &[(0.0, 0.1), (0.0, -21.3), (1e300, 0.0)]);
    assert_real_bits(&trace[2], (-21.3f64).to_bits());
}

#[test]
fn a_disabled_limiter_passes_its_input_and_recovers_from_a_nan_at_once() {
    let block = LimitSlewRate {
        enable: false,
        ..limiter(2.0, -3.0, 0.5)
    };
    let steps = [
        (0.0, 1.0),
        (1.0, f64::from_bits(PAYLOAD_NAN)),
        (2.0, 100.0),
        (2.0, -0.0),
    ];
    let mut region = init_region(&block);
    for (t, u) in steps {
        let want = if u.is_nan() {
            CANONICAL_NAN
        } else {
            u.to_bits()
        };
        let y = tick(&block, &mut region, t, u);
        assert_eq!(real(&y).to_bits(), want, "at {t}");
        assert_eq!(region[..], [want; 2], "at {t}");
    }
    // The advance leaves both words alone.
    tick(&block, &mut region, 3.0, 5.0);
    let mut words = region.to_vec();
    block.advance_state(&region.ctx(9.0, &NoopDiagnostics), &mut words);
    assert_eq!(words, region[..]);
}

#[test]
fn one_interval_equals_the_same_interval_in_parts_with_the_input_held() {
    let block = limiter(1.0, -2.0, 1.0);
    // On the straight line, exact: 1 s of the 1 s before the switch.
    let (whole, _) = drive(&block, &[(0.0, 0.0), (0.0, 2.0), (1.0, 0.0)]);
    let (parts, _) = drive(
        &block,
        &[
            (0.0, 0.0),
            (0.0, 2.0),
            (0.25, 2.0),
            (0.875, 2.0),
            (1.0, 0.0),
        ],
    );
    assert!(whole.last().unwrap().bit_eq(parts.last().unwrap()));
    // Across the switch and into the lag, wherever the frames fall: each part rounds, within the
    // 42 units of two parts of `held_input_split_tests.rs`, for each cut after the first.
    let (whole, _) = drive(&block, &[(0.0, 0.0), (0.0, 2.0), (3.0, 0.0)]);
    for cuts in [&[0.5][..], &[1.0], &[1.5], &[0.3, 1.1, 1.7, 2.9]] {
        let mut steps = vec![(0.0, 0.0), (0.0, 2.0)];
        steps.extend(cuts.iter().map(|&t| (t, 2.0)));
        steps.push((3.0, 0.0));
        let (trace, _) = drive(&block, &steps);
        let units = units_of(
            2.0,
            real(trace.last().unwrap()),
            real(whole.last().unwrap()),
        );
        assert!(units <= 42.0 * cuts.len() as f64, "{cuts:?}: {units}");
    }
}

#[test]
fn a_region_copied_between_frames_continues_bit_for_bit() {
    // What a snapshot between two frames carries: the words and the accepted time. The cuts fall
    // on a rate region, on both sides of a switch, in the lag and at a repeated time.
    let block = limiter(1.0 / 3.0, -0.7, 0.9);
    let steps = [
        (0.0, 0.7),
        (0.3, 4.1),
        (0.3, 2.3),
        (1.1, 0.9),
        (2.7, 0.4),
        (2.9, -6.0),
        (17.0, -6.1),
        (18.0, 0.0),
    ];
    let (trace, end) = drive(&block, &steps);
    for cut in 1..steps.len() {
        let (_, before) = drive(&block, &steps[..cut]);
        let mut region = Region::after(before.to_vec(), before.time());
        for (&(t, u), want) in steps[cut..].iter().zip(&trace[cut..]) {
            let y = tick(&block, &mut region, t, u);
            assert!(y.bit_eq(want), "cut at frame {cut}, at {t}");
        }
        assert_eq!(region, end, "cut at frame {cut}");
    }
}

#[test]
fn the_advance_alone_moves_the_output_and_the_commit_alone_the_held_input() {
    let block = limiter(2.0, -3.0, 0.5);
    let mut region = init_region(&block);
    tick(&block, &mut region, 0.0, 1.0);
    tick(&block, &mut region, 0.0, 50.0);
    let mut words = region.to_vec();
    let cx = region.ctx(1.5, &NoopDiagnostics);
    block.advance_state(&cx, &mut words);
    assert_eq!(words[Y], 4.0f64.to_bits(), "1 + 2*1.5");
    assert_eq!(words[HELD_U], 50.0f64.to_bits());
    let advanced = words.clone();
    block.update_state(&cx, &super::input(8.0), &mut words);
    assert_eq!(words, advanced);
    block.commit_state(&cx, &super::input(8.0), &mut words);
    assert_eq!(words, [4.0f64.to_bits(), 8.0f64.to_bits()]);
}
