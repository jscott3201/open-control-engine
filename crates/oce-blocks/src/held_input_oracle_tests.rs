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
//! - `slew_step`: at the rate, `y + r h` rounds twice. The choice of branch rests on the switch
//!   time `t1 = (d - b) / r`: the distance, the band, their difference and the division each
//!   round once, so `r t1` is within `3u |d|` of the exact travel to the switch (the division
//!   adds `u r t1 <= u |d|`, inside that figure, as long as `t1` is a normal number). After the
//!   switch the argument of `g` is `(h - t1) / td`: the subtraction is exact or rounds once,
//!   and it carries `t1`'s error, worth below `3u |d|` in the result because the decay moves by
//!   at most the band per time constant; the `(v - b) + b g` rounding adds below `5u M`. With
//!   `|d| <= 2M` the total is below `11u M`, and each of the three products (`r td`, `r h`,
//!   `b g`) can add half a unit of `M` where it underflows; the linear region is the decay step.
//!   The bound asserted is **13 units of `M`**.
//!
//!   **Its domain is `td >= 1e-290` s.** The count above needs `t1` and `h - t1` to be normal
//!   numbers wherever they matter. `t1` can be as small as `td 2^-52` (a distance one unit
//!   outside the band), and that is subnormal below about `td = 2^-970`, `1e-292`: the division
//!   then keeps too few digits and the error is unbounded in units of `M` (the review of GitHub
//!   #1227 measured `4.4e12`). At `td >= 1e-290` a `t1` or an `h - t1` that is subnormal stands
//!   for a travel below `2^-1022 r`, and outside the band `r < |d| / td <= 2M / 1e-290`, which
//!   is below `2^965 M`: that travel is below `2^-57 M`, under a unit of `M` whatever the
//!   division rounds to. The rows at `td = 1e-290`, at `1e-13` and at `1e-15`, the smallest
//!   `td` that `LimitSlewRate` and `Ramp` pass, hold the bound there.
//!
//!   **Where `v - y` overflows** the same operations run on halves, and halving and doubling
//!   are exact, so the count and the bound are the same. The end-of-rate-phase guard returns
//!   the state at the switch, `v - b`, where the exact response is within the travel's rounding
//!   of it: inside the same `3u |d|`.
//!
//! The worst distances over the table with the pinned `libm` are 2 units for the decay step and
//! 1.08 for the slew step away from the largest doubles (1 over the rows with an overflowing
//! distance, and 3 over the rows on that path's edges: a half distance within a few units of a
//! half band, and a step one unit either side of the switch time); they are the worst over these
//! rows, not bounds, and the tripwires at the end of the file hold the kernels near them.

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

/// One row of the table: its kernel, its case label and its operands with the reference last.
fn rows() -> impl Iterator<Item = (&'static str, &'static str, Vec<f64>)> {
    KERNEL_TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split('\t');
            let kernel = fields.next().expect("a kernel name");
            let case = fields.next().expect("a case label");
            (kernel, case, fields.map(word_value).collect())
        })
}

#[test]
fn every_fraction_row_is_within_one_unit_of_the_exact_fraction() {
    let mut worst = 0;
    let mut count = 0;
    for (kernel, _, row) in rows() {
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
    for (kernel, _, row) in rows() {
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

/// The slew rows fall in groups that reach different parts of the kernel; each group has its
/// own worst distance, so that a loosening in one part is not hidden by another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlewGroup {
    /// The rows of the first table: finite distances, away from the largest doubles.
    Ordinary,
    /// One double either side of a region edge, and steps around saturation after the switch.
    Edges,
    /// The classes' floors of the time constant and the rates, and the lowest time constant
    /// the accuracy bound is stated for.
    Floors,
    /// A finite distance whose travel rounds past the largest double before the switch.
    TravelOverflows,
    /// A `v - y` that overflows: the distance in halves.
    DistanceOverflows,
    /// The edges of the halves path: a half distance within a few units of a half band, on
    /// both sides, and steps one unit either side of the switch time.
    HalvesEdges,
}

const SLEW_GROUPS: [SlewGroup; 6] = [
    SlewGroup::Ordinary,
    SlewGroup::Edges,
    SlewGroup::Floors,
    SlewGroup::TravelOverflows,
    SlewGroup::DistanceOverflows,
    SlewGroup::HalvesEdges,
];

fn slew_group(case: &str) -> SlewGroup {
    if case.starts_with("halves-") {
        SlewGroup::HalvesEdges
    } else if case.starts_with("overflow-") {
        SlewGroup::DistanceOverflows
    } else if case.starts_with("travel-overflows") {
        SlewGroup::TravelOverflows
    } else if case.ends_with("-random") {
        // `limit-slew-rate-floors-random` and its like; the first table's rows are `random`.
        SlewGroup::Floors
    } else if case.ends_with("-one-inside-edge")
        || case.ends_with("-one-outside-edge")
        || case.ends_with("-decay-near-saturation")
    {
        SlewGroup::Edges
    } else {
        SlewGroup::Ordinary
    }
}

/// The rows of one group, and the worst distance over them in units of the larger operand.
fn slew_rows_within_tolerance(group: SlewGroup) -> Worst {
    let mut worst = Worst::default();
    for (kernel, case, row) in rows() {
        if kernel != "slew" || slew_group(case) != group {
            continue;
        }
        let [y, v, td, h, falling, rising, reference] = row[..] else {
            panic!("slew row {row:?}");
        };
        let got = slew_step(y, v, td, h, falling, rising);
        let units = units_of(larger(y, v), got, reference);
        assert!(
            got.is_finite() && units <= SLEW_TOLERANCE,
            "{case}: slew_step({y:e}, {v:e}, {td:e}, {h:e}, {falling:e}, {rising:e}) = {got:e}, \
             exact {reference:e}: {units} units"
        );
        assert_eq!(
            (v - y).is_infinite(),
            matches!(group, SlewGroup::DistanceOverflows | SlewGroup::HalvesEdges),
            "{case} is in the wrong group"
        );
        worst.see(units);
    }
    worst
}

#[test]
fn every_slew_row_is_within_thirteen_units_of_the_larger_operand_of_the_exact_response() {
    for (group, rows, seen) in SLEW_GROUPS
        .into_iter()
        .zip(SLEW_ROWS)
        .map(|(g, (r, s))| (g, r, s))
    {
        let worst = slew_rows_within_tolerance(group);
        assert_eq!(worst.rows, rows, "{group:?} rows");
        assert!(
            worst.units <= seen,
            "worst {group:?} distance moved to {} units",
            worst.units
        );
    }
}

/// Rows per slew group, in the order of [`SLEW_GROUPS`], each with a tripwire just above the
/// worst distance measured over the group with the pinned `libm`, in units of the larger
/// operand: 1.078125, 1, 1, 0, 1 and 3. They are the worst over these rows, not bounds (the review
/// of GitHub #1227 measured 3.0 on adversarial steps beside the switch time); the bound is
/// [`SLEW_TOLERANCE`].
const SLEW_ROWS: [(usize, f64); 6] = [
    (1724, 1.5),
    (240, 1.5),
    (300, 1.5),
    (2, 0.5),
    (308, 1.5),
    (223, 3.5),
];

/// The first table's rows are still the first rows, unchanged: the review's fix moved no bit of
/// them, and the kernel is held to the same references.
#[test]
fn the_rows_of_the_first_table_come_first_and_stay_ordinary() {
    let slew: Vec<SlewGroup> = rows()
        .filter(|(kernel, _, _)| *kernel == "slew")
        .map(|(_, case, _)| slew_group(case))
        .collect();
    assert!(
        slew[..1724]
            .iter()
            .all(|group| *group == SlewGroup::Ordinary)
    );
    assert!(
        slew[1724..]
            .iter()
            .all(|group| *group != SlewGroup::Ordinary)
    );
}

/// Just above the worst decay distance over the table with the pinned `libm` (2 units of the
/// larger operand): a tripwire well inside the derived tolerance, so that a change that loosens
/// the kernel is seen even though it stays within the bound.
const WORST_DECAY_SEEN: f64 = 2.5;
/// The table has the three kernels and nothing else, and no row is skipped by the tests above.
#[test]
fn the_table_holds_only_the_three_kernels() {
    let mut names: Vec<&str> = rows().map(|(kernel, _, _)| kernel).collect();
    assert_eq!(names.len(), 40 + 1380 + 2797);
    names.dedup();
    assert_eq!(names, ["fraction", "decay", "slew"]);
}
