//! The pulse lattice rule itself (`pulse_lattice.rs`; issue #910,
//! `docs/design/dwell-expiry-tolerance.md` section 4.2): the table both copies of the rule answer,
//! agreement with the note's formula on drawn operands of every class, exact lattice instants at
//! every magnitude, the cost bound, and the cap on narrow stretches.
//!
//! [`reference_high`] restates the rule from the note's formula with `f64::next_up` for the unit
//! and `f64::min` for the minimum, where the helper reads the exponent field and compares.

use crate::dwell_tests::{Draws, two_to};
use crate::math;
use crate::pulse_lattice::pulse_high;

/// The rule as the design note writes it, independent of the helper's arithmetic: with
/// `tol = min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, width / 4, (1 - width) / 4)` and
/// `x = (t - anchor) / period + tol`, high when `x - floor(x) < width`; low for a `t` or an
/// `anchor` that is not finite.
fn reference_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    if !(t.is_finite() && anchor.is_finite()) {
        return false;
    }
    let scale = t.abs().max(anchor.abs());
    let unit = if scale == f64::MAX {
        two_to(971)
    } else {
        scale.next_up() - scale
    };
    let tolerance = (1e-9 + 4.0 * unit / period)
        .min(width / 4.0)
        .min((1.0 - width) / 4.0);
    let x = (t - anchor) / period + tolerance;
    x - math::floor(x) < width
}

/// The cases this helper and the golden generator's own copy both answer. The generator links no
/// engine crate (the anti-tautology firewall), so the two copies of the rule are bound by data
/// both read: the same file, checked here and by `pulse_lattice::tests` in `tools/golden-gen`.
const SHARED_CASES: &str = include_str!("../../../tools/golden-gen/pulse_lattice_cases.txt");

/// One row of [`SHARED_CASES`]: `t`, `anchor`, `period` and `width`, the expected answer and the
/// label.
fn shared_case(line: &str) -> ([f64; 4], bool, &str) {
    let fields: Vec<&str> = line.splitn(6, ' ').collect();
    assert_eq!(fields.len(), 6, "{line}");
    let operand = |field: &str| {
        let hex = field.strip_prefix("0x").expect("a hex bit pattern");
        f64::from_bits(u64::from_str_radix(hex, 16).expect("a 64-bit pattern"))
    };
    let expected = match fields[4] {
        "true" => true,
        "false" => false,
        other => panic!("an answer, not {other:?}"),
    };
    let operands = [
        operand(fields[0]),
        operand(fields[1]),
        operand(fields[2]),
        operand(fields[3]),
    ];
    (operands, expected, fields[5].trim())
}

#[test]
fn the_helper_answers_every_case_of_the_table_the_golden_generator_shares() {
    let mut answers = [0_u32; 2];
    for line in SHARED_CASES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let ([t, anchor, period, width], expected, label) = shared_case(line);
        assert_eq!(pulse_high(t, anchor, period, width), expected, "{label}");
        assert_eq!(
            reference_high(t, anchor, period, width),
            expected,
            "the note's formula: {label}"
        );
        answers[usize::from(expected)] += 1;
    }
    assert!(answers[0] >= 16 && answers[1] >= 12, "{answers:?}");
}

/// A drawn `f64` of magnitude about `2^e` for `e` in `[low, high)`, of either sign.
fn drawn_magnitude(draws: &mut Draws, low: i32, high: i32) -> f64 {
    let span = u64::try_from(high - low).expect("an ordered range");
    let exponent = low + i32::try_from(draws.next() % span).expect("a small exponent");
    let mantissa = 1.0 + (draws.next() >> 12) as f64 / two_to(52);
    let sign = if draws.next() & 1 == 0 { 1.0 } else { -1.0 };
    sign * mantissa * two_to(exponent)
}

#[test]
fn the_helper_agrees_with_the_note_formula_on_drawn_operands() {
    let mut draws = Draws(0x0910_0910);
    let mut answers = [0_u32; 2];
    for _ in 0..200_000 {
        let t = drawn_magnitude(&mut draws, -20, 32);
        let anchor = if draws.next().is_multiple_of(4) {
            t - drawn_magnitude(&mut draws, -4, 8)
        } else {
            drawn_magnitude(&mut draws, -20, 32)
        };
        let period = drawn_magnitude(&mut draws, -10, 12).abs();
        let width = (draws.next() >> 11) as f64 / two_to(53);
        if width <= 0.0 {
            continue;
        }
        let high = pulse_high(t, anchor, period, width);
        assert_eq!(
            high,
            reference_high(t, anchor, period, width),
            "t {t:e}, anchor {anchor:e}, period {period:e}, width {width}"
        );
        answers[usize::from(high)] += 1;
    }
    assert!(answers[0] > 50_000 && answers[1] > 50_000, "{answers:?}");

    // Any bit pattern for the time and the anchor, NaN and the infinities included: the helper
    // is total and still the formula.
    for _ in 0..200_000 {
        let t = f64::from_bits(draws.next());
        let anchor = f64::from_bits(draws.next());
        let period = f64::from_bits(draws.next() >> 1);
        let width = (draws.next() >> 11) as f64 / two_to(53);
        if !(period.is_finite() && period > 0.0 && width > 0.0) {
            continue;
        }
        assert_eq!(
            pulse_high(t, anchor, period, width),
            reference_high(t, anchor, period, width),
            "t {t:e}, anchor {anchor:e}, period {period:e}, width {width}"
        );
    }
}

/// Cell indices whose starts lie near time zero and near a year, 1e9 s and 1.7e9 s on either
/// side, for a lattice of `period` seconds.
fn cells_at_every_magnitude(period: f64) -> Vec<f64> {
    let mut cells = Vec::new();
    for magnitude in [0.0, 31_536_000.0, 1e9, 1.7e9] {
        let centre = math::floor(magnitude / period);
        for step in -40..40 {
            cells.push(centre + f64::from(step));
            cells.push(-centre + f64::from(step));
        }
    }
    cells
}

#[test]
fn exact_lattice_instants_read_rising_inclusive_and_falling_exclusive_at_every_magnitude() {
    // Every operand is a short binary fraction, so every start, fall and midpoint below is exact.
    for anchor in [0.0, -3.25, 7.5, two_to(31)] {
        for period in [0.25, 0.75, 1.5, 3.0, 64.0] {
            for width in [0.25, 0.5, 0.75] {
                for cell in cells_at_every_magnitude(period) {
                    let start = anchor + cell * period;
                    let fall = start + width * period;
                    let end = start + period;
                    let high_middle = start + width * period / 2.0;
                    let low_middle = fall + (1.0 - width) * period / 2.0;
                    let case = format!("anchor {anchor}, period {period}, width {width}");
                    assert!(
                        pulse_high(start, anchor, period, width),
                        "start {start}: {case}"
                    );
                    assert!(
                        !pulse_high(fall, anchor, period, width),
                        "fall {fall}: {case}"
                    );
                    assert!(
                        pulse_high(end, anchor, period, width),
                        "next start {end}: {case}"
                    );
                    assert!(pulse_high(high_middle, anchor, period, width), "{case}");
                    assert!(!pulse_high(low_middle, anchor, period, width), "{case}");
                }
            }
        }
    }
}

#[test]
fn a_frame_counts_as_on_an_edge_within_the_stated_cost_and_not_beyond_it() {
    // The cost the note states: a frame up to 1e-9 * period + 4 * ulp(|t|) before an edge counts
    // as on it. Half of that before reads as on the edge; one and a half before, as before it.
    let period = 0.75;
    let width = 0.5;
    for cell in cells_at_every_magnitude(period) {
        let start = cell * period;
        let fall = start + width * period;
        for (edge, high_on_it) in [(start, true), (fall, false)] {
            let unit = edge.abs().next_up() - edge.abs();
            let cost = 1e-9 * period + 4.0 * unit;
            assert_eq!(
                pulse_high(edge - 0.5 * cost, 0.0, period, width),
                high_on_it,
                "half the cost before {edge}"
            );
            assert_eq!(
                pulse_high(edge - 1.5 * cost, 0.0, period, width),
                !high_on_it,
                "one and a half times the cost before {edge}"
            );
        }
    }
    // At 1.7e9 s the cost is 9.5e-7 s (and 1e-9 of the period is 7.5e-10 s of it).
    let unit = 1.7e9_f64.next_up() - 1.7e9;
    assert!((1e-9 * period + 4.0 * unit - 9.54e-7).abs() < 1e-9);
}

#[test]
fn narrow_stretches_keep_exact_edges_whichever_stretch_is_narrow() {
    // The cap keeps the tolerance below a quarter of the narrower stretch, so a frame exactly on
    // a start reads high and one exactly on a fall low however narrow either stretch is, down to
    // a few units of the quotient (t - anchor) / period. Below that the quotient's own rounding
    // decides: a stretch of 2^-52 of the period is half a unit of a quotient past 2, and the fall
    // at -1.5 - 2^-52 of the cell from -2.5 (anchor 0.5) rounds onto the next start.
    assert_eq!(-1.5 - two_to(-52) - 0.5, -2.0);
    let narrow = [two_to(-20), two_to(-40), two_to(-48)];
    let widths = narrow
        .iter()
        .flat_map(|&stretch| [stretch, 1.0 - stretch])
        .chain([1e-37]);
    for width in widths {
        for anchor in [0.5, two_to(20) + 0.5] {
            for cell in [-3.0, 0.0, 1.0, 1000.0] {
                let start = anchor + cell;
                let fall = start + width;
                let case = format!("width {width:e}, anchor {anchor}, cell {cell}");
                assert!(pulse_high(start, anchor, 1.0, width), "start: {case}");
                // A fall narrower than a unit of the clock rounds onto a start: not a frame.
                if fall != start && fall != start + 1.0 {
                    assert!(!pulse_high(fall, anchor, 1.0, width), "fall: {case}");
                }
                // Half the low stretch before the start, and half the high stretch after it.
                let before = start - (1.0 - width) / 2.0;
                let inside = start + width / 2.0;
                if before != start {
                    assert!(!pulse_high(before, anchor, 1.0, width), "before: {case}");
                }
                if inside != start && inside != fall {
                    assert!(pulse_high(inside, anchor, 1.0, width), "inside: {case}");
                }
            }
        }
    }
}
