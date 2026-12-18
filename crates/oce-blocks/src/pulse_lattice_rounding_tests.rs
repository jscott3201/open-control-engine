//! `VariablePulse`'s rounded cycle start on the pulse lattice (`pulse_lattice.rs`,
//! `rounded_cycle_high_with_probe`; issue #1179): the table both copies of the rule answer,
//! agreement with the rule's formula on drawn operands of every class, the plain lattice wherever
//! the rounding moves nothing, the tolerance at each rounded edge and where its cost exceeds the
//! move, widths of 1 and more, and the rounding's own overflow.
//!
//! [`reference_cycle_high`] restates the engine's rule, the same scaled formula in the same order,
//! with `f64::next_up` for the unit and `f64::min` for the minimum, and the vendored `Reals.Round`
//! formula for the six-decimal rounding, where the helper reads the exponent field, compares and
//! calls `discrete_sampled::buildings_round_six`: it checks the transcription, not the source.
//! [`source_cycle_high`] is `VariablePulse.mo`'s formula in seconds with no tolerance, which the
//! edge and coverage tests compare against.

use crate::dwell_tests::{Draws, two_to};
use crate::math;

fn cycle_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    crate::pulse_lattice::rounded_cycle_high_with_probe(
        t,
        anchor,
        period,
        width,
        Default::default(),
    )
}

fn pulse_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    crate::pulse_lattice::pulse_high_with_probe(t, anchor, period, width, Default::default())
}

/// `Buildings.Utilities.Math.Functions.round(x, n=6)`: `floor(x*fac + 0.5)/fac` for `x > 0`,
/// otherwise `ceil(x*fac - 0.5)/fac`, with `fac = 10^6` (the same formula as the vendored
/// `CDL/Reals/Round.mo`).
fn round_six(x: f64) -> f64 {
    let fac = 1e6;
    if x > 0.0 {
        math::floor(x * fac + 0.5) / fac
    } else {
        math::ceil(x * fac - 0.5) / fac
    }
}

/// The lattice's tolerance in cells as the module docs write it.
fn reference_tolerance(t: f64, anchor: f64, period: f64, width: f64) -> f64 {
    let scale = t.abs().max(anchor.abs());
    let unit = if scale == f64::MAX {
        two_to(971)
    } else {
        scale.next_up() - scale
    };
    let cap = if width < 1.0 {
        (width / 4.0).min((1.0 - width) / 4.0)
    } else {
        0.25
    };
    (1e-9 + 4.0 * unit / period).min(cap)
}

/// The rounded cycle at a given tolerance in cells: `k = floor(x)` with
/// `x = (t - anchor) / period + tolerance`, and true when the position against the cell's start
/// moved by `round(k * period, 6) - k * period` lies in `[0, width)`.
pub(crate) fn reference_cycle_high_at(
    t: f64,
    anchor: f64,
    period: f64,
    width: f64,
    tolerance: f64,
) -> bool {
    if !(t.is_finite() && anchor.is_finite() && period.is_finite() && period > 0.0) {
        return false;
    }
    let x = (t - anchor) / period + tolerance;
    let k = math::floor(x);
    let whole = k * period;
    let position = (x - k) - (round_six(whole) - whole) / period;
    (0.0..width).contains(&position)
}

/// `VariablePulse.mo`'s cycle as written, in seconds and with no tolerance:
/// `t_sta = anchor + round(integer((t - anchor) / period) * period, 6)`,
/// true when `t_sta <= t < t_sta + width * period`.
fn source_cycle_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    let start = anchor + round_six(math::floor((t - anchor) / period) * period);
    t >= start && t < start + width * period
}

/// The rule as the module docs write it, independent of the helper's arithmetic.
fn reference_cycle_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    if !(t.is_finite() && anchor.is_finite() && period.is_finite() && period > 0.0) {
        return false;
    }
    let tolerance = reference_tolerance(t, anchor, period, width);
    reference_cycle_high_at(t, anchor, period, width, tolerance)
}

/// The cases this helper and the golden generator's own copy both answer, as for the plain
/// lattice (`pulse_lattice_tests`).
const SHARED_CASES: &str = include_str!("../../../tools/golden-gen/variable_pulse_cycle_cases.txt");

#[test]
fn the_helper_answers_every_case_of_the_table_the_golden_generator_shares() {
    let mut answers = [0_u32; 2];
    for line in SHARED_CASES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<&str> = line.splitn(6, ' ').collect();
        assert_eq!(fields.len(), 6, "{line}");
        let operand = |field: &str| {
            let hex = field.strip_prefix("0x").expect("a hex bit pattern");
            f64::from_bits(u64::from_str_radix(hex, 16).expect("a 64-bit pattern"))
        };
        let [t, anchor, period, width] = [0, 1, 2, 3].map(|i| operand(fields[i]));
        let expected = match fields[4] {
            "true" => true,
            "false" => false,
            other => panic!("an answer, not {other:?}"),
        };
        let label = fields[5].trim();
        assert_eq!(cycle_high(t, anchor, period, width), expected, "{label}");
        assert_eq!(
            reference_cycle_high(t, anchor, period, width),
            expected,
            "the formula: {label}"
        );
        answers[usize::from(expected)] += 1;
    }
    assert!(answers[0] >= 16 && answers[1] >= 16, "{answers:?}");
}

/// A drawn `f64` of magnitude about `2^e` for `e` in `[low, high)`, of either sign.
fn drawn_magnitude(draws: &mut Draws, low: i32, high: i32) -> f64 {
    let span = u64::try_from(high - low).expect("an ordered range");
    let exponent = low + i32::try_from(draws.next() % span).expect("a small exponent");
    let mantissa = 1.0 + (draws.next() >> 12) as f64 / two_to(52);
    let sign = if draws.next() & 1 == 0 { 1.0 } else { -1.0 };
    sign * mantissa * two_to(exponent)
}

/// A width in `(0, 1)`, or 1, a width above 1, or `+inf`.
fn drawn_width(draws: &mut Draws) -> f64 {
    match draws.next() % 8 {
        0 => 1.0,
        1 => 1.0 + (draws.next() >> 11) as f64 / two_to(53),
        2 => f64::INFINITY,
        _ => (draws.next() >> 11) as f64 / two_to(53),
    }
}

#[test]
fn the_helper_agrees_with_the_formula_on_drawn_operands() {
    let mut draws = Draws(0x1179_1179);
    let mut answers = [0_u32; 2];
    for _ in 0..200_000 {
        let t = drawn_magnitude(&mut draws, -20, 32);
        let anchor = if draws.next().is_multiple_of(4) {
            t - drawn_magnitude(&mut draws, -4, 8)
        } else {
            drawn_magnitude(&mut draws, -20, 32)
        };
        let period = drawn_magnitude(&mut draws, -10, 12).abs();
        let width = drawn_width(&mut draws);
        if width <= 0.0 {
            continue;
        }
        let high = cycle_high(t, anchor, period, width);
        assert_eq!(
            high,
            reference_cycle_high(t, anchor, period, width),
            "t {t:e}, anchor {anchor:e}, period {period:e}, width {width}"
        );
        answers[usize::from(high)] += 1;
    }
    assert!(answers[0] > 50_000 && answers[1] > 50_000, "{answers:?}");

    // Frames near the rounded edges of decimal periods that are not multiples of 1e-6 s, where
    // the rounding decides: the plain lattice reads a share of them the other way.
    let mut moved = 0_u32;
    for _ in 0..200_000 {
        let denominator = [3.0, 7.0, 9.0, 11.0, 13.0][usize::try_from(draws.next() % 5).unwrap()];
        let period = (1 + draws.next() % 100) as f64 / denominator;
        let anchor = drawn_magnitude(&mut draws, -10, 20);
        let k = (draws.next() % 2000) as f64 - 1000.0;
        let width = drawn_width(&mut draws);
        if width <= 0.0 {
            continue;
        }
        let start = round_six(k * period);
        let edge = if draws.next() & 1 == 0 || width >= 1.0 {
            start
        } else {
            start + width * period
        };
        let t = anchor + edge + drawn_magnitude(&mut draws, -40, -18);
        let high = cycle_high(t, anchor, period, width);
        assert_eq!(
            high,
            reference_cycle_high(t, anchor, period, width),
            "t {t:e}, anchor {anchor:e}, period {period:e}, width {width}"
        );
        moved += u32::from(width < 1.0 && high != pulse_high(t, anchor, period, width));
    }
    assert!(moved > 20_000, "{moved}");

    // Any bit pattern for the time, the anchor and the period, NaN, the infinities and negative
    // periods included: the helper is total and still the formula.
    for _ in 0..200_000 {
        let t = f64::from_bits(draws.next());
        let anchor = f64::from_bits(draws.next());
        let period = f64::from_bits(draws.next());
        let width = drawn_width(&mut draws);
        if width <= 0.0 {
            continue;
        }
        assert_eq!(
            cycle_high(t, anchor, period, width),
            reference_cycle_high(t, anchor, period, width),
            "t {t:e}, anchor {anchor:e}, period {period:e}, width {width}"
        );
    }
}

#[test]
fn where_the_rounding_moves_nothing_the_answer_is_the_plain_lattice_bit_for_bit() {
    // Every multiple of these periods is a multiple of 1e-6 s that rounds to itself, so the shift
    // is 0 and the two rules are the same operations. Drawn frames near each cell's edges.
    let mut draws = Draws(0x1179_0910);
    for anchor in [0.0, -3.25, 7.5, two_to(31)] {
        for period in [0.25, 0.75, 1.5, 3.0, 4.0, 64.0] {
            for width in [0.25, 0.5, 0.75] {
                for _ in 0..2000 {
                    let cell = f64::from(i32::try_from(draws.next() % 4001).unwrap() - 2000);
                    let offset = drawn_magnitude(&mut draws, -50, 0);
                    let edge = if draws.next() & 1 == 0 { 0.0 } else { width };
                    let t = anchor + (cell + edge) * period + offset;
                    assert_eq!(
                        cycle_high(t, anchor, period, width),
                        pulse_high(t, anchor, period, width),
                        "t {t}, anchor {anchor}, period {period}, width {width}"
                    );
                }
            }
        }
    }
}

/// The cost of the tolerance in seconds at `t`: `1e-9 * period + 4 * ulp(max(|t|, |anchor|))`.
fn cost(t: f64, anchor: f64, period: f64) -> f64 {
    let scale = t.abs().max(anchor.abs());
    1e-9 * period + 4.0 * (scale.next_up() - scale)
}

#[test]
fn a_frame_counts_as_on_a_rounded_edge_within_the_stated_cost_and_not_beyond_it() {
    // Period 2/3 s, width 1/2. Cell 1 starts at round(2/3, 6) = 0.666667 (later than 2/3) and ends
    // a third of a second after it; cell 2's start 1.333333 comes before its integer step at 4/3,
    // so that step opens it, and it ends a third of a second after 1.333333.
    let period = 2.0 / 3.0;
    let half = 0.5;
    let third = period / 2.0;
    let edges = [
        (0.666_667, true),
        (0.666_667 + third, false),
        (4.0 / 3.0, true),
        (1.333_333 + third, false),
    ];
    for (edge, high_on_it) in edges {
        let cost = cost(edge, 0.0, period);
        assert_eq!(
            source_cycle_high(edge, 0.0, period, half),
            high_on_it,
            "{edge}"
        );
        assert_eq!(cycle_high(edge, 0.0, period, half), high_on_it, "on {edge}");
        assert_eq!(
            cycle_high(edge - 0.5 * cost, 0.0, period, half),
            high_on_it,
            "half the cost before {edge}"
        );
        assert_eq!(
            cycle_high(edge - 1.5 * cost, 0.0, period, half),
            !high_on_it,
            "one and a half times the cost before {edge}"
        );
    }
    // Between the integer step at 2/3 and the rounded start the frame is false, and between the
    // rounded start 1.333333 and the integer step at 4/3 it is still in cell 1, after its end.
    for t in [2.0 / 3.0, 0.666_666_8, 1.333_333, 1.333_333_2] {
        assert!(!cycle_high(t, 0.0, period, half), "t {t}");
    }
}

#[test]
fn the_tolerance_covers_a_start_moved_later_exactly_where_its_cost_exceeds_the_move() {
    // The cycle at k = 1 of a period of 2/3 s starts at round(2/3, 6) = 0.666667 s from its
    // anchor, a third of a microsecond after the frame on anchor + 2/3. From an anchor at 2^28 s
    // the cost, 1e-9 * 2/3 s plus four units of 2^28 s (2.4e-7 s), is below the move: the frame
    // reads false, as in the source. From 2^29 s the cost is 4.8e-7 s, above it: the frame
    // counts as on the start and reads true, a frame early.
    // The source reads every one of these frames false. At 2^28 and 2^30 s it is before the
    // moved start of cycle 1. At 2^29 s the frame, `anchor + 2/3` in `f64`, lies a unit short of
    // 2/3 after the anchor, so the source's `integer` takes cycle 0, whose end at u = 1,
    // `anchor + 1 * 2/3`, is the same `f64`: `time < t_end` is false, and at u = 1/2 the frame is
    // past that cycle's end.
    let period = 2.0 / 3.0;
    for (anchor, covered) in [(two_to(28), false), (two_to(29), true), (two_to(30), true)] {
        let t = anchor + period;
        assert_eq!(cost(t, anchor, period) > THIRD_OF_A_MICROSECOND, covered);
        for width in [0.5, 1.0] {
            assert_eq!(
                cycle_high(t, anchor, period, width),
                covered,
                "t0 {anchor}, u {width}"
            );
            assert!(
                !source_cycle_high(t, anchor, period, width),
                "the source: t0 {anchor}, u {width}"
            );
        }
    }
    // From time 0 the relative term decides. At a period of 200/3 s it is 6.7e-8 s, below the
    // move, and the frame on the period reads false, as in the source. At 2000/3 s it is 6.7e-7 s,
    // and at 86400/7 s (a start moved 1.4e-7 s later) 1.2e-5 s: the frame on the period reads true
    // where the source's start is later and the source reads false. This is the tolerance's
    // documented cost, a frame up to it before an edge counting as on it, not a wrong answer.
    for (period, covered) in [
        (200.0 / 3.0, false),
        (2000.0 / 3.0, true),
        (86400.0 / 7.0, true),
    ] {
        assert!(round_six(period) > period, "a start moved later: {period}");
        for width in [0.5, 1.0] {
            assert_eq!(
                cycle_high(period, 0.0, period, width),
                covered,
                "period {period}, u {width}"
            );
            assert!(!source_cycle_high(period, 0.0, period, width));
        }
        // Beyond the cost, before the rounded start, both read false.
        let start = round_six(period);
        let before = start - 1.5 * cost(start, 0.0, period);
        assert!(!cycle_high(before, 0.0, period, 0.5), "period {period}");
        assert!(
            !source_cycle_high(before, 0.0, period, 0.5),
            "period {period}"
        );
    }
}

#[test]
fn a_frame_before_an_end_moved_later_counts_as_on_it_where_the_cost_exceeds_the_move() {
    // The mirror of the test above, at a falling edge. The cycle at k = 1 of a period of 2000/3 s
    // starts at 666.666667 s and ends half a period later, at 1000.0000003 s: the source reads
    // the frame at 1000 s true. The tolerance's cost there, 6.7e-7 s, exceeds the third of a
    // microsecond to the end, so the engine counts the frame as on the end and reads it false:
    // the same documented cost, a frame up to it before an edge counting as on it. At 200/3 s
    // the end is 100.0000003 s and the cost 6.7e-8 s: both read the frame at 100 s true.
    for (period, t, engine) in [(2000.0 / 3.0, 1000.0, false), (200.0 / 3.0, 100.0, true)] {
        let end = round_six(period) + 0.5 * period;
        assert!(
            end > t && end - t < 4e-7,
            "an end moved later past {t}: {end}"
        );
        assert_eq!(cost(t, 0.0, period) > end - t, !engine, "period {period}");
        assert!(
            source_cycle_high(t, 0.0, period, 0.5),
            "the source: period {period}"
        );
        assert_eq!(cycle_high(t, 0.0, period, 0.5), engine, "period {period}");
    }
}

/// How far the rounding moves a start of a period in thirds of a second: a third of 1e-6 s.
const THIRD_OF_A_MICROSECOND: f64 = 1.0 / 3.0e6;

#[test]
fn widths_of_one_and_more_open_a_gap_only_where_the_rounding_moves_an_edge() {
    // The source's window [t_sta, t_sta + u * period) is the whole cycle at u = 1 only where the
    // rounding moves nothing. With a period of 2/3 s, cell 1 (start 0.666667, later) is false from
    // 2/3 until its start at every width, and cell 2 (start 1.333333, earlier) is false from
    // 1.333333 + u * 2/3 until the step at 2 while that end comes before it.
    let period = 2.0 / 3.0;
    for width in [1.0, 1.000_000_1, 1.5, 1e300, f64::INFINITY] {
        assert!(!cycle_high(2.0 / 3.0, 0.0, period, width), "u {width}");
        assert!(cycle_high(0.666_667, 0.0, period, width), "u {width}");
        assert!(cycle_high(1.0, 0.0, period, width), "u {width}");
        assert!(cycle_high(4.0 / 3.0, 0.0, period, width), "u {width}");
        assert!(cycle_high(2.0, 0.0, period, width), "u {width}");
    }
    assert!(!cycle_high(1.999_999_7, 0.0, period, 1.0));
    assert!(cycle_high(1.999_999_6, 0.0, period, 1.0));
    // 1.333333 + 1.0000001 * 2/3 is about 1.99999973: 1.9999999 is still in the gap.
    assert!(!cycle_high(1.999_999_9, 0.0, period, 1.000_000_1));
    for width in [1.5, f64::INFINITY] {
        assert!(cycle_high(1.999_999_9, 0.0, period, width), "u {width}");
    }
    // A period whose multiples round to themselves has no gap: true on every frame of a run.
    for k in 0..400 {
        let t = f64::from(k) * 0.1;
        for width in [1.0, 2.0, f64::INFINITY] {
            assert!(cycle_high(t, 0.0, 0.4, width), "t {t}, u {width}");
        }
    }
}

#[test]
fn a_cycle_start_too_large_to_round_reads_false() {
    // round(k * period, 6) multiplies by 1e6 first: 1e303 * 1e6 is +inf, the source's start is
    // +inf and its cycle false. Below that the start is finite.
    assert_eq!(1e303 * 1e6, f64::INFINITY);
    assert!((1e302_f64 * 1e6).is_finite());
    for width in [0.5, 1.0, f64::INFINITY] {
        assert!(!cycle_high(1e303, 0.0, 1.0, width), "u {width}");
        assert!(
            !cycle_high(-1e303, 0.0, 1.0, width),
            "u {width}, before the anchor"
        );
        assert!(
            !reference_cycle_high(1e303, 0.0, 1.0, width),
            "the formula, u {width}"
        );
    }
}

#[test]
fn signed_zeros_open_the_first_cycle() {
    // round(0, 6) is ceil(-0.5) / 1e6 = -0: the first cycle starts on its anchor whatever the
    // signs of the zeros.
    assert_eq!(round_six(0.0).to_bits(), (-0.0_f64).to_bits());
    for (t, anchor) in [(0.0, 0.0), (-0.0, 0.0), (0.0, -0.0), (-0.0, -0.0)] {
        for width in [0.5, 1.0, f64::INFINITY] {
            assert!(
                cycle_high(t, anchor, 1.0 / 3.0, width),
                "t {t}, t0 {anchor}"
            );
        }
        assert!(!cycle_high(t + 0.2, anchor, 1.0 / 3.0, 0.5), "t0 {anchor}");
    }
}
