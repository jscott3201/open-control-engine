//! One step of a held-input kernel against the same step taken in two parts.
//!
//! A host that adds a frame inside an interval must not move the result, so the design note
//! (`docs/design/block-wise-hold.md`, section 10) asks that one step equal the same step in
//! parts "to a stated bound". The note gives only a measured figure, for its slew script
//! ("parts within `1e-12`", on operands of order 1 to 100); the bounds below are derived, and
//! stated like the oracle's, in units in the last place of the larger operand `M`.
//!
//! **Derivation.** Let `E` be the bound of one step against the exact response
//! (`held_input_oracle_tests.rs`: 9 units of `M` for the decay step, 13 for the slew step).
//! The exact response composes: over `h1` then `h2` it is the response over `h1 + h2`. So
//!
//! - the single step is within `E` of the exact response over `h`;
//! - the first part is within `E` of the exact state after `h1`, and that error reaches the end
//!   multiplied by at most 1 (both equations contract toward the input, at the rate or faster);
//! - the second part adds its own `E`, on operands no larger than `M` plus that error;
//! - and the parts do not cover exactly `h`: `h1 = fl(h s)` and `h2 = fl(h - h1)` sum to `h`
//!   within one rounding (`2^-53 h`), and each step number or product formed from them rounds
//!   once more. For the decay that moves `e^-a` by at most `3 * 2^-53 * a e^-a <= 1.2 * 2^-53`
//!   of the distance, under 3 units of `M`; for the slew step the travel `rate * h` moves by
//!   the same relative amount, under 3 units of `M` again, since the travel never exceeds the
//!   distance.
//!
//! The parts therefore agree with the single step within `3 E + 3`: **30 units of `M` for the
//! decay step and 42 for the slew step**. At `M = 100` those are `4.3e-13` and `6.0e-13`, inside
//! the note's measured `1e-12`; the note's figure is absolute and holds only near that
//! magnitude, where these scale with the operands. The sweeps below measure 3 units and 1.625.
//!
//! **Domain.** Finite operands with a finite `v - y`: where the distance of a slew step
//! overflows, the single step is at the rate throughout and the parts are not
//! (`held_input_slew_tests.rs` pins that limit), so no bound holds there. Saturation is inside
//! the bound: a single saturated step returns the input itself and the parts land within it.

use crate::held_input::{decay_step, slew_step};
use crate::held_input_test_support::{larger, log_uniform, signed, uniform, units_of, xorshift};

/// Units of the larger operand between a decay step and the same step in two parts.
const DECAY_SPLIT_BOUND: f64 = 30.0;
/// Units of the larger operand between a slew step and the same step in two parts.
const SLEW_SPLIT_BOUND: f64 = 42.0;

/// A step `h` cut at a random point, as a host that adds a frame would: `(h1, h2)`.
fn cut(state: &mut u64, h: f64) -> (f64, f64) {
    let first = h * uniform(state, 0.0, 1.0);
    (first, h - first)
}

#[test]
fn a_decay_step_equals_the_same_step_in_two_parts_within_thirty_units() {
    let mut state = 0x1211_0301;
    let mut worst = 0.0f64;
    for round in 0..60_000 {
        let (x, target) = match round % 4 {
            0 => (signed(&mut state, -10, 10), signed(&mut state, -10, 10)),
            1 => (signed(&mut state, -300, 300), signed(&mut state, -300, 300)),
            // A pair whose difference overflows: the single step and each part may take
            // different forms.
            2 => (
                log_uniform(&mut state, 1023, 1024),
                -log_uniform(&mut state, 1023, 1024),
            ),
            _ => (
                signed(&mut state, -1074 + 52, -1000),
                signed(&mut state, -1074 + 52, -1000),
            ),
        };
        let t = log_uniform(&mut state, -40, 40);
        // Step numbers from 1e-18 to 1e18, and half the rounds within a few time constants.
        let h = if xorshift(&mut state) & 1 == 0 {
            t * log_uniform(&mut state, -60, 60)
        } else {
            t * log_uniform(&mut state, -10, 6)
        };
        let (h1, h2) = cut(&mut state, h);
        let whole = decay_step(x, target, h / t);
        let parts = decay_step(decay_step(x, target, h1 / t), target, h2 / t);
        let units = units_of(larger(x, target), whole, parts);
        assert!(
            units <= DECAY_SPLIT_BOUND,
            "({x:e}, {target:e}) over {h:e} / {t:e} cut at {h1:e}: {whole:e} against {parts:e}, \
             {units} units"
        );
        worst = worst.max(units);
    }
    assert!(
        worst <= WORST_DECAY_SPLIT_SEEN,
        "worst split distance moved to {worst}"
    );
}

#[test]
fn a_slew_step_equals_the_same_step_in_two_parts_within_forty_two_units() {
    let mut state = 0x1211_0302;
    let mut worst = 0.0f64;
    let (mut across, mut total) = (0, 0);
    for round in 0..60_000 {
        let wide = round % 4 == 0;
        let (rising, falling) = if wide {
            (
                log_uniform(&mut state, -100, 100),
                -log_uniform(&mut state, -100, 100),
            )
        } else {
            (
                log_uniform(&mut state, -10, 10),
                -log_uniform(&mut state, -10, 10),
            )
        };
        let td = log_uniform(&mut state, -40, 40);
        let v = if wide {
            signed(&mut state, -200, 200)
        } else {
            signed(&mut state, -10, 10)
        };
        let rate = if xorshift(&mut state) & 1 == 0 {
            rising
        } else {
            falling
        };
        let band = rate * td;
        // Inside the linear region, just outside it, or far outside it.
        let y = match round % 3 {
            0 => v - band * uniform(&mut state, 0.0, 1.0),
            1 => v - band * uniform(&mut state, 1.0, 30.0),
            _ => v - band * log_uniform(&mut state, 0, 30),
        };
        if !(v - y).is_finite() || !y.is_finite() {
            continue;
        }
        let switch_time = (((v - y) - band) / rate).max(0.0);
        let h = if round % 2 == 0 {
            // Around the switch, so that it falls in the first part, the second, or neither.
            switch_time * uniform(&mut state, 0.0, 2.0) + td * log_uniform(&mut state, -10, 6)
        } else {
            td * log_uniform(&mut state, -60, 60)
        };
        if !h.is_finite() {
            continue;
        }
        let (h1, h2) = cut(&mut state, h);
        let whole = slew_step(y, v, td, h, falling, rising);
        let first = slew_step(y, v, td, h1, falling, rising);
        let parts = slew_step(first, v, td, h2, falling, rising);
        let units = units_of(larger(y, v), whole, parts);
        assert!(
            units <= SLEW_SPLIT_BOUND,
            "slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e}) cut at {h1:e}: \
             {whole:e} against {parts:e}, {units} units"
        );
        worst = worst.max(units);
        total += 1;
        if switch_time > 0.0 && h > switch_time {
            across += 1;
        }
    }
    assert!(
        total > 50_000 && across > 5_000,
        "{across} of {total} cross the switch"
    );
    assert!(
        worst <= WORST_SLEW_SPLIT_SEEN,
        "worst split distance moved to {worst}"
    );
}

/// Just above the worst split distance the decay sweep measures with the pinned `libm` (3
/// units): a tripwire inside the derived bound, so a change that loosens a kernel shows before
/// it reaches the bound.
const WORST_DECAY_SPLIT_SEEN: f64 = 4.0;
/// The same for the slew step (1.625 units measured).
const WORST_SLEW_SPLIT_SEEN: f64 = 2.5;
