//! `slew_step` near the largest doubles: a distance `v - y` that overflows, a travel
//! `rate * h` that does, and the proof that handling them moved no other bit.
//!
//! The lead decision of 2026-12-18 on issue #1211 (from the review of GitHub #1227): the slew
//! kernel returns the finite, correct response whenever it is representable, which for finite
//! `y` and `v` is always. The kernel as first written did not: with an infinite distance it
//! stayed at the rate for the whole step. It now forms the distance in halves, and guards the
//! end of the rate phase. A second decision of the same day: an infinite state at the rate keeps
//! its infinity where `rate * h` overflows against it. An infinite input and an infinite step are
//! outside the promise, and pinned here as the kernel's rustdoc states them. The exact values here are the oracle's
//! (`tests/fixtures/held_input/kernels.tsv`, the `overflow-` and `travel-overflows` rows).
//!
//! **No bit changed elsewhere.** [`first_written_form`] keeps the kernel as first written, in
//! this module. Over 240,000 seeded steps and every slew row of the oracle's table, wherever
//! the distance is finite and that form's result is finite, the kernel returns the same bits.

use crate::held_input::{decay_fraction, decay_step, slew_step};
use crate::held_input_test_support::{
    larger, log_uniform, signed, smallest, uniform, units_of, word_value, xorshift,
};

/// The slew step as first written (GitHub #1227 before its review): no halves, no guard.
fn first_written_form(y: f64, v: f64, td: f64, h: f64, falling: f64, rising: f64) -> f64 {
    let d = v - y;
    let (rate, band) = if d < falling * td {
        (falling, falling * td)
    } else if d > rising * td {
        (rising, rising * td)
    } else {
        return decay_step(y, v, h / td);
    };
    let switch_time = (d - band) / rate;
    if h <= switch_time {
        return y + rate * h;
    }
    let g = decay_fraction((h - switch_time) / td);
    if g == 1.0 { v } else { (v - band) + band * g }
}

/// The oracle's table, for its slew rows.
const KERNEL_TABLE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/held_input/kernels.tsv"
));

#[test]
fn an_overflowing_distance_gives_the_exact_response_at_the_rate_and_past_the_switch() {
    let (y, v): (f64, f64) = (-1e308, 1e308);
    assert!((v - y).is_infinite());
    // Before the switch: at the rate.
    assert_eq!(slew_step(y, v, 10.0, 1e7, -1e300, 1e300), -9e307);
    // Past it (band 1e308, so the switch is at 10 s): the decay, `v - 1e308 e^-0.5`, where the
    // first form returned 5e307.
    let got = slew_step(y, v, 10.0, 15.0, -1e307, 1e307);
    assert!(
        units_of(1e308, got, 3.934_693_402_873_665_7e307) <= 2.0,
        "{got:e}"
    );
    assert_eq!(first_written_form(y, v, 10.0, 15.0, -1e307, 1e307), 5e307);
    // Long past it, where the first form returned an infinity that no later step left.
    let got = slew_step(y, v, 10.0, 100.0, -1e307, 1e307);
    assert!((9.9987e307..9.9989e307).contains(&got), "{got:e}");
    assert_eq!(
        slew_step(y, v, 10.0, 1e3, -1e307, 1e307).to_bits(),
        v.to_bits()
    );
    assert_eq!(
        slew_step(v, y, 10.0, 1e3, -1e307, 1e307).to_bits(),
        y.to_bits()
    );
    assert_eq!(
        first_written_form(y, v, 10.0, 1e3, -1e307, 1e307),
        f64::INFINITY
    );
}

#[test]
fn a_band_that_overflows_beside_an_overflowing_distance_is_still_classified() {
    // rate * td = 2e308 overflows, and it is below v - y = 3.6e308: the step is at the rate
    // (the exact response is -7.977e307), where the first form took it for linear.
    let got = slew_step(-f64::MAX, f64::MAX, 2e8, 1e8, -1e300, 1e300);
    assert!((-7.98e307..-7.97e307).contains(&got), "{got:e}");
    let was = first_written_form(-f64::MAX, f64::MAX, 2e8, 1e8, -1e300, 1e300);
    assert!((-3.84e307..-3.82e307).contains(&was), "{was:e}");
    let mirrored = slew_step(f64::MAX, -f64::MAX, 2e8, 1e8, -1e300, 1e300);
    assert_eq!(mirrored.to_bits(), (-got).to_bits());
    // Where even half the band is infinite no finite distance is outside it: the decay step,
    // through its finite fallback.
    let (y, v) = (-1e308, 1e308);
    let got = slew_step(y, v, 1e200, 5e199, -1e200, 1e200);
    assert_eq!(got.to_bits(), decay_step(y, v, 0.5).to_bits());
    assert!(got.is_finite());
}

#[test]
fn a_travel_that_rounds_past_the_largest_double_ends_at_the_switch_state() {
    // The review's case, inside the classes' parameter floors: h <= t1, and rate * h rounds to
    // an infinity. The exact response is the largest double.
    let (rate, td, h): (f64, f64, f64) = (7.906_465_048_834_357e300, 1e-13, 22_737_002.234_991_834);
    assert!((rate * h).is_infinite());
    assert_eq!(
        slew_step(0.0, f64::MAX, td, h, -rate, rate).to_bits(),
        f64::MAX.to_bits()
    );
    assert_eq!(
        first_written_form(0.0, f64::MAX, td, h, -rate, rate),
        f64::INFINITY
    );
    // Its mirror image, falling.
    assert_eq!(
        slew_step(0.0, -f64::MAX, td, h, -rate, rate).to_bits(),
        (-f64::MAX).to_bits()
    );
    // The guard is for a finite state: an infinite one keeps its infinity at the rate.
    assert_eq!(
        slew_step(f64::INFINITY, 0.0, td, 1.0, -rate, rate),
        f64::INFINITY
    );
    assert_eq!(
        slew_step(f64::NEG_INFINITY, 0.0, td, 1.0, -rate, rate),
        f64::NEG_INFINITY
    );
}

#[test]
fn an_infinite_state_at_the_rate_keeps_its_infinity_where_the_travel_overflows() {
    // Lead decision of 2026-12-18 on issue #1211: the source's `der(y)` is the finite rate, so
    // an infinite state never comes back. The sum as written was `inf - inf`, a NaN.
    let (rate, h): (f64, f64) = (1e300, 1e10);
    assert!((rate * h).is_infinite());
    assert!(first_written_form(f64::INFINITY, 0.0, 1.0, h, -rate, rate).is_nan());
    for v in [0.0, -72.0, 0.1, f64::MAX, -f64::MAX] {
        // Falling from +inf and rising from -inf, toward a finite input of either sign.
        for y in [f64::INFINITY, f64::NEG_INFINITY] {
            for step in [h, 1.0, f64::MIN_POSITIVE, f64::MAX] {
                let got = slew_step(y, v, 1.0, step, -rate, rate);
                assert_eq!(
                    got.to_bits(),
                    y.to_bits(),
                    "from {y} toward {v} over {step:e}"
                );
            }
        }
    }
    // Toward the opposite infinity too: still at the finite rate.
    assert_eq!(
        slew_step(f64::INFINITY, f64::NEG_INFINITY, 1.0, h, -rate, rate),
        f64::INFINITY
    );
    assert_eq!(
        slew_step(f64::NEG_INFINITY, f64::INFINITY, 1.0, h, -rate, rate),
        f64::NEG_INFINITY
    );
    // A NaN anywhere still gives a NaN.
    for y in [f64::INFINITY, f64::NEG_INFINITY] {
        assert!(slew_step(y, f64::NAN, 1.0, h, -rate, rate).is_nan());
        assert!(slew_step(y, 0.0, f64::NAN, h, -rate, rate).is_nan());
        assert!(slew_step(y, 0.0, 1.0, f64::NAN, -rate, rate).is_nan());
        // Its own infinity as the input is `inf - inf`, short of saturation.
        assert!(slew_step(y, y, 1.0, 1.0, -rate, rate).is_nan());
    }
    assert!(slew_step(f64::NAN, 0.0, 1.0, h, -rate, rate).is_nan());
}

#[test]
fn an_infinite_held_input_is_outside_the_promise_and_returns_what_the_rustdoc_says() {
    // While the travel is finite the state slews at the rate, the exact response.
    assert_eq!(slew_step(0.0, f64::INFINITY, 1.0, 2.5, -1.0, 1.0), 2.5);
    assert_eq!(slew_step(0.0, f64::NEG_INFINITY, 1.0, 2.5, -1.0, 1.0), -2.5);
    // Where `rate * h` rounds past the largest double the result is `v - rate * td`, the
    // infinity, although the exact response is finite here: -1.7e308 + 2.5e308 = 8.0e307.
    let rate: f64 = 1e308;
    assert!((rate * 2.5).is_infinite());
    assert_eq!(
        slew_step(-1.7e308, f64::INFINITY, 1.0, 2.5, -rate, rate),
        f64::INFINITY
    );
    assert_eq!(
        slew_step(1.7e308, f64::NEG_INFINITY, 1.0, 2.5, -rate, rate),
        f64::NEG_INFINITY
    );
    // The review's case of the travel overflowing from zero.
    let (rate, td, h): (f64, f64, f64) = (7.906_465_048_834_357e300, 1e-13, 22_737_002.234_991_834);
    assert_eq!(
        slew_step(0.0, f64::INFINITY, td, h, -rate, rate),
        f64::INFINITY
    );
}

#[test]
fn an_infinite_step_is_outside_the_domain_and_returns_what_the_rustdoc_says() {
    let h = f64::INFINITY;
    // The limit of the response, `v` itself: in the linear region, and past a finite switch.
    assert_eq!(
        slew_step(0.05, 0.1, 3.0, h, -0.3, 0.3).to_bits(),
        0.1f64.to_bits()
    );
    assert_eq!(
        slew_step(-72.0, 0.1, 3.0, h, -0.3, 0.3).to_bits(),
        0.1f64.to_bits()
    );
    assert_eq!(
        slew_step(72.0, 0.1, 3.0, h, -0.3, 0.3).to_bits(),
        0.1f64.to_bits()
    );
    assert_eq!(
        slew_step(-1e308, 1e308, 10.0, h, -1e307, 1e307).to_bits(),
        1e308f64.to_bits()
    );
    // A switch time that itself rounds to an infinity: the state at the switch, `v - rate * td`.
    let (rate, td): (f64, f64) = (1e-300, 1e10);
    assert!(((1e10 - rate * td) / rate).is_infinite());
    assert_eq!(
        slew_step(0.0, 1e10, td, h, -rate, rate).to_bits(),
        (1e10 - rate * td).to_bits()
    );
    assert_eq!(
        slew_step(0.0, -1e10, td, h, -rate, rate).to_bits(),
        (-1e10 + rate * td).to_bits()
    );
    // An infinite state at the rate is returned as it is, and an infinite time constant has
    // no step number.
    assert_eq!(
        slew_step(f64::INFINITY, 0.0, 1.0, h, -1.0, 1.0),
        f64::INFINITY
    );
    assert!(slew_step(0.0, 1.0, f64::INFINITY, h, -1.0, 1.0).is_nan());
}

/// The review's adversarial step (the second round on GitHub #1227 measured three units; its
/// comment gives no operands, so these two are from a search of this kernel's own port): `h`
/// at the switch time and a band far below one unit of the operands. The result passes `v`.
#[test]
fn a_step_at_the_switch_time_passes_the_input_by_three_units_at_most() {
    // Direct path.
    let (y, v) = (
        f64::from_bits(0xBFBE_B218_87AC_09C8),
        f64::from_bits(0x3FBC_5847_1262_769B),
    );
    let (td, h, rate) = (
        f64::from_bits(0x3C84_361C_7761_86C7),
        f64::from_bits(0x4182_A528_E379_9993),
        f64::from_bits(0x3E39_550F_E06F_BF25),
    );
    assert!(rate * td < 0.01 * (v - f64::from_bits(v.to_bits() - 1)));
    let got = slew_step(y, v, td, h, -rate, rate);
    assert_eq!(units_of(larger(y, v), got, v), 3.0, "{got:e} past {v:e}");
    assert!(got > v);
    // The halves path.
    let (y, v) = (
        f64::from_bits(0xFFED_9F0A_7671_8749),
        f64::from_bits(0x7FE9_487A_B9C7_2BA2),
    );
    let (td, h, rate) = (
        f64::from_bits(0x4332_CA58_04D8_1C70),
        f64::from_bits(0x4770_1EB3_B46F_25AF),
        f64::from_bits(0x787B_3F79_8AD0_F0D0),
    );
    assert!((v - y).is_infinite());
    let got = slew_step(y, v, td, h, -rate, rate);
    assert_eq!(units_of(larger(y, v), got, v), 3.0, "{got:e} past {v:e}");
    assert!(got > v);
}

/// Finite operands near the largest doubles: a state and an input of opposite signs and huge
/// magnitude, with rates and time constants that put the step in every region.
fn near_the_largest(state: &mut u64) -> (f64, f64, f64, f64, f64, f64) {
    let huge = |state: &mut u64| {
        if xorshift(state).is_multiple_of(4) {
            f64::MAX
        } else {
            log_uniform(state, 1020, 1024)
        }
    };
    let (mut y, mut v) = (huge(state), -huge(state));
    if xorshift(state) & 1 == 0 {
        (y, v) = (v, y);
    }
    let (rising, falling, td) = if xorshift(state) & 1 == 0 {
        (
            log_uniform(state, 940, 1023),
            -log_uniform(state, 940, 1023),
            log_uniform(state, -20, 90),
        )
    } else {
        (
            log_uniform(state, -20, 20),
            -log_uniform(state, -20, 20),
            log_uniform(state, -20, 20),
        )
    };
    let rate = if v > y { rising } else { falling };
    // Around the switch time, formed in halves so that it is finite here.
    let switch_time = ((v * 0.5 - y * 0.5 - rate * 0.5 * td) / rate * 2.0).max(0.0);
    let h = if switch_time.is_finite() && !xorshift(state).is_multiple_of(4) {
        switch_time * uniform(state, 0.0, 2.0) + td * log_uniform(state, -10, 6)
    } else {
        td * log_uniform(state, -30, 30)
    };
    (y, v, td, h.min(f64::MAX / 2.0), falling, rising)
}

#[test]
fn every_step_between_finite_operands_is_finite_and_between_them() {
    let mut state = 0x1211_0401;
    let (mut overflowing, mut repaired) = (0, 0);
    for _ in 0..120_000 {
        let (y, v, td, h, falling, rising) = near_the_largest(&mut state);
        let got = slew_step(y, v, td, h, falling, rising);
        let (low, high) = (y.min(v), y.max(v));
        let outside = if got < low {
            units_of(larger(y, v), got, low)
        } else if got > high {
            units_of(larger(y, v), got, high)
        } else {
            0.0
        };
        // Three units: beside the switch time the distance, the division behind `t1` and the
        // travel `rate * h` each round by up to one unit of the larger operand, and the sum
        // then lands on a multiple of that unit (see the test below for a step that reaches it).
        assert!(
            got.is_finite() && outside <= 3.0,
            "slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e}) = {got:e}"
        );
        // Fed back as the state, the next step is finite too: nothing sticks at an infinity.
        let next = slew_step(got, v, td, h, falling, rising);
        assert!(next.is_finite(), "second step from {got:e} toward {v:e}");
        if (v - y).is_infinite() {
            overflowing += 1;
        }
        if !first_written_form(y, v, td, h, falling, rising).is_finite() {
            repaired += 1;
        }
    }
    // The sweep reaches the halves form often, and the cases the first form got wrong.
    assert!(
        overflowing > 20_000 && repaired > 2_000,
        "{overflowing} {repaired}"
    );
}

#[test]
fn the_halves_form_meets_the_direct_form_where_the_distance_starts_to_overflow() {
    let mut state = 0x1211_0402;
    for _ in 0..2_000 {
        let v = log_uniform(&mut state, 1021, 1024);
        // The smallest magnitude of a negative state whose distance to `v` overflows, and the
        // double before it, whose distance is the largest double.
        let first = smallest(|m| (v + m).is_infinite(), 0.0, f64::MAX);
        let last = f64::from_bits(first.to_bits() - 1);
        let rising = log_uniform(&mut state, 940, 1023);
        let td = log_uniform(&mut state, -20, 80);
        let h = td * log_uniform(&mut state, -10, 10);
        let halves = slew_step(-first, v, td, h, -rising, rising);
        let direct = slew_step(-last, v, td, h, -rising, rising);
        assert!((v + first).is_infinite() && (v + last).is_finite());
        // Neighbouring states: the two forms give neighbouring results.
        let apart = units_of(f64::MAX, halves, direct);
        assert!(
            apart <= 8.0,
            "{apart} units between the forms: ({v:e}, {td:e}, {h:e}, {rising:e})"
        );
    }
}

/// Ordinary and wide operands, as the other sweeps of this kernel draw them.
fn ordinary(state: &mut u64, round: u32) -> (f64, f64, f64, f64, f64, f64) {
    let wide = round.is_multiple_of(4);
    let (rising, falling) = if wide {
        (
            log_uniform(state, -100, 100),
            -log_uniform(state, -100, 100),
        )
    } else {
        (log_uniform(state, -10, 10), -log_uniform(state, -10, 10))
    };
    let td = log_uniform(state, -40, 40);
    let v = if wide {
        signed(state, -200, 200)
    } else {
        signed(state, -10, 10)
    };
    let rate = if xorshift(state) & 1 == 0 {
        rising
    } else {
        falling
    };
    let band = rate * td;
    let y = match round % 3 {
        0 => v - band * uniform(state, 0.0, 1.0),
        1 => v - band * uniform(state, 1.0, 30.0),
        _ => v - band * log_uniform(state, 0, 30),
    };
    let switch_time = (((v - y) - band) / rate).max(0.0);
    let h = if round.is_multiple_of(2) && switch_time.is_finite() {
        switch_time * uniform(state, 0.0, 2.0) + td * log_uniform(state, -10, 6)
    } else {
        td * log_uniform(state, -60, 60)
    };
    (y, v, td, h, falling, rising)
}

#[test]
fn no_bit_moved_where_the_distance_and_the_first_result_are_finite() {
    let mut state = 0x1211_0403;
    let mut compared = 0;
    for round in 0..240_000u32 {
        let (y, v, td, h, falling, rising) = if round.is_multiple_of(2) {
            ordinary(&mut state, round / 2)
        } else {
            near_the_largest(&mut state)
        };
        let was = first_written_form(y, v, td, h, falling, rising);
        if !(v - y).is_finite() || !was.is_finite() {
            continue;
        }
        let got = slew_step(y, v, td, h, falling, rising);
        assert_eq!(
            got.to_bits(),
            was.to_bits(),
            "slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e})"
        );
        compared += 1;
    }
    assert!(compared >= 150_000, "only {compared} steps compared");
    // And every slew row of the oracle's table with a finite distance, the 1,724 of the first
    // table among them.
    let mut rows = 0;
    for line in KERNEL_TABLE
        .lines()
        .filter(|line| line.starts_with("slew\t"))
    {
        let operands: Vec<f64> = line.split('\t').skip(2).map(word_value).collect();
        let [y, v, td, h, falling, rising, _reference] = operands[..] else {
            panic!("slew row {line:?}");
        };
        let was = first_written_form(y, v, td, h, falling, rising);
        if (v - y).is_finite() && was.is_finite() {
            let got = slew_step(y, v, td, h, falling, rising);
            assert_eq!(got.to_bits(), was.to_bits(), "{line}");
            rows += 1;
        }
    }
    assert_eq!(rows, ROWS_WITH_A_FINITE_DISTANCE_AND_FIRST_RESULT);
}

/// The slew rows of the table whose distance is finite and that the first form answered with a
/// finite value: all 2,266 with a finite distance but the two `travel-overflows` rows.
const ROWS_WITH_A_FINITE_DISTANCE_AND_FIRST_RESULT: usize = 2264;
