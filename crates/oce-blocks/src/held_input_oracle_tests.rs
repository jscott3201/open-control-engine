//! The held-input kernels against an independent high-precision oracle.
//!
//! `tests/fixtures/held_input/kernels.tsv` holds, for each row, the operands and the correctly
//! rounded **exact** response of the vendored equation, from `derive_kernels.py` beside it: exact
//! rational arithmetic around one `decimal` exponential, evaluated in the equations' own form
//! (event by event for the slew limiter) and not in the kernels'. It shares no code with the
//! engine or `libm`. The rows cover each branch threshold on both sides, step numbers from
//! `1e-18` to `1e18` and the ends of the `f64` range, subnormal and huge time constants and
//! steps, signed zeros, the pair whose difference overflows, and seeded random operands.
//!
//! **The tolerances, and why they are not zero.** The kernels are a few rounded operations
//! around one `expm1`, which the pinned `libm` does not round correctly, so they are not the
//! correctly rounded response. Their error is bounded in units in the last place of the *larger
//! operand* `M`, not of the result: a step through zero has a result far smaller than its
//! operands, and its last place measures nothing. With `u = 2^-53`, so that `u M` is below one
//! unit of `M`:
//!
//! - `decay_fraction`: one unit of the result. `expm1` is within one unit on the pinned table
//!   and the negation is exact.
//! - `decay_step`, increment form `x + (t - x) g`: the difference, the product and the sum each
//!   round once (`u` each, relative) and `g` is within one unit (`2u`), so the error is below
//!   `4u |t - x| g + u |result| <= 8u M + u M`: under 9 units of `M` when the operands have
//!   opposite signs, and under 5 when they do not. The fallback `x e^-a + t g` has two
//!   products, two function values and one sum: below `(3u + 3u + u) M`, 7 units. Saturation
//!   returns `t` where the exact response is within `2^-54 |t - x| <= u M` of it. A product
//!   that underflows is below `2^-1022`, where its relative terms vanish and half the smallest
//!   subnormal, at most half a unit of `M`, takes their place. The bound asserted is
//!   **9 units of `M`**.
//! - `slew_step`: at the rate, `y + r h` rounds twice and the choice of branch rests on a
//!   switch time whose error, times the rate, is below `3u |d|`; after the switch the argument
//!   of `g` carries that same error, worth below `3u |d|` in the result, on top of the
//!   `(v - b) + b g` rounding (below `5u M`). With `|d| <= 2M` the total is below `11u M`, and
//!   each of the three products (`r td`, `r h`, `b g`) can add half a unit of `M` where it
//!   underflows; the linear region is the decay step. The bound asserted is
//!   **13 units of `M`**.
//!
//! The worst distances over the table with the pinned `libm` are 2 units for the decay step
//! and 1.08 for the slew step; the tripwires at the end of the file hold the kernels near those.

use crate::held_input::{decay_fraction, decay_step, slew_step};
use crate::held_input_test_support::{larger, units_apart, units_of, word_value};

/// The oracle's table: see the module header and the header of the file itself.
const KERNEL_TABLE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/held_input/kernels.tsv"
));

/// Units of the larger operand a decay step may be from the exact response.
const DECAY_TOLERANCE: f64 = 9.0;
/// Units of the larger operand a slew step may be from the exact response.
const SLEW_TOLERANCE: f64 = 13.0;

/// The worst distance seen per kernel, and the rows read.
#[derive(Default)]
struct Worst {
    rows: usize,
    units: f64,
}

impl Worst {
    fn see(&mut self, units: f64) {
        self.rows += 1;
        if units > self.units {
            self.units = units;
        }
    }
}

fn rows() -> impl Iterator<Item = Vec<f64>> + Clone {
    KERNEL_TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').skip(2).map(word_value).collect())
}

fn kernels() -> impl Iterator<Item = &'static str> {
    KERNEL_TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').next().expect("a kernel name"))
}

#[test]
fn every_fraction_row_is_within_one_unit_of_the_exact_fraction() {
    let mut worst = 0;
    let mut count = 0;
    for (kernel, row) in kernels().zip(rows()) {
        if kernel != "fraction" {
            continue;
        }
        let [a, reference] = row[..] else {
            panic!("fraction row {row:?}");
        };
        let got = decay_fraction(a);
        let units = units_apart(got, reference);
        assert!(units <= 1, "g({a:e}) = {got:e}, exact {reference:e}");
        worst = worst.max(units);
        count += 1;
    }
    assert_eq!(count, 40, "fraction rows");
    assert!(worst <= 1);
}

#[test]
fn every_decay_row_is_within_nine_units_of_the_larger_operand_of_the_exact_response() {
    let mut worst = Worst::default();
    for (kernel, row) in kernels().zip(rows()) {
        if kernel != "decay" {
            continue;
        }
        let [x, target, a, reference] = row[..] else {
            panic!("decay row {row:?}");
        };
        let got = decay_step(x, target, a);
        let units = units_of(larger(x, target), got, reference);
        assert!(
            got.is_finite() && units <= DECAY_TOLERANCE,
            "decay_step({x:e}, {target:e}, {a:e}) = {got:e}, exact {reference:e}: {units} units"
        );
        worst.see(units);
    }
    assert_eq!(worst.rows, 1380, "decay rows");
    assert!(
        worst.units <= WORST_DECAY_SEEN,
        "worst decay distance moved to {} units",
        worst.units
    );
}

#[test]
fn every_slew_row_is_within_thirteen_units_of_the_larger_operand_of_the_exact_response() {
    let mut worst = Worst::default();
    for (kernel, row) in kernels().zip(rows()) {
        if kernel != "slew" {
            continue;
        }
        let [y, v, td, h, falling, rising, reference] = row[..] else {
            panic!("slew row {row:?}");
        };
        let got = slew_step(y, v, td, h, falling, rising);
        let units = units_of(larger(y, v), got, reference);
        assert!(
            got.is_finite() && units <= SLEW_TOLERANCE,
            "slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e}) = {got:e}, \
             exact {reference:e}: {units} units"
        );
        worst.see(units);
    }
    assert_eq!(worst.rows, 1724, "slew rows");
    assert!(
        worst.units <= WORST_SLEW_SEEN,
        "worst slew distance moved to {} units",
        worst.units
    );
}

/// Just above the worst decay distance over the table with the pinned `libm` (2 units of the
/// larger operand): a tripwire well inside the derived tolerance, so that a change that loosens
/// the kernel is seen even though it stays within the bound.
const WORST_DECAY_SEEN: f64 = 2.5;
/// The same for the slew step (1.078125 units measured).
const WORST_SLEW_SEEN: f64 = 1.5;

/// The table has the three kernels and nothing else, and no row is skipped by the tests above.
#[test]
fn the_table_holds_only_the_three_kernels() {
    let mut names: Vec<&str> = kernels().collect();
    assert_eq!(names.len(), 40 + 1380 + 1724);
    names.dedup();
    assert_eq!(names, ["fraction", "decay", "slew"]);
}
