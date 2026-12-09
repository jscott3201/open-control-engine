//! The dwell-expiry rule itself (`dwell.rs`; issue #883,
//! `docs/design/dwell-expiry-tolerance.md`): the edge of the tolerance to the unit, the cap and
//! the tie that set it at a quarter of the duration, the inputs that take no tolerance, both
//! signs of the clock, subnormals and the largest frame time.
//!
//! [`reference_reached`] restates the rule from the note's formula with `f64::next_up` for the
//! unit, where the block's helper reads the exponent field; the `Stage` test oracles use it too.

use crate::dwell::{dwell_reached, ulp_for_tests};
use crate::numeric::Expression;

#[test]
fn an_overflowing_dwell_gap_faults_only_when_the_tolerance_is_used() {
    use crate::numeric::{Fault, NonFinite, Probe, Site};
    for (value, duration, expect_fault) in [
        (-1.0, 1.0, false),
        (-f64::MAX, 0.0, false),
        (-f64::MAX, 1.0, true),
    ] {
        let cell = core::cell::Cell::new(None);
        let reached = crate::dwell::dwell_reached_with_probe(
            Probe::recording(&cell),
            value,
            f64::MAX,
            duration,
            0.0,
        );
        assert!(!reached);
        assert_eq!(reached, reference_reached(value, f64::MAX, duration, 0.0));
        assert_eq!(
            cell.get(),
            expect_fault.then_some(Fault {
                site: Site::Expression(Expression::DwellGap),
                kind: NonFinite::PositiveInfinity
            })
        );
    }
}

/// `2^exponent` for the exponent of a normal `f64`, built from its bits: `std`'s `powi` is not
/// allowed in this crate (issue #399).
pub(crate) fn two_to(exponent: i32) -> f64 {
    let biased = u64::try_from(exponent + 1023).expect("an exponent of a normal f64");
    assert!((1..=2046).contains(&biased), "{exponent}");
    f64::from_bits(biased << 52)
}

/// The rule as the design note writes it, independent of the helper's arithmetic: `value >=
/// target`, or `target - value <= min(1e-9 * d + 4 * ulp(max(|t|, |target|)), d / 4)` for a
/// positive finite `d` and a finite gap and scale.
pub(crate) fn reference_reached(value: f64, target: f64, duration: f64, t: f64) -> bool {
    if value >= target {
        return true;
    }
    if !(duration > 0.0 && duration.is_finite()) {
        return false;
    }
    let scale = t.abs().max(target.abs());
    let gap = target - value;
    if !(gap.is_finite() && scale.is_finite()) {
        return false;
    }
    let unit = if scale == f64::MAX {
        two_to(971)
    } else {
        scale.next_up() - scale
    };
    gap <= (1e-9 * duration + 4.0 * unit).min(duration / 4.0)
}

/// A fixed sequence of 64-bit patterns (SplitMix64), so every run draws the same cases.
pub(crate) struct Draws(pub(crate) u64);

impl Draws {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// `x` moved `steps` representable values up (down for a negative `steps`).
fn stepped(x: f64, steps: i32) -> f64 {
    let mut out = x;
    for _ in 0..steps.unsigned_abs() {
        out = if steps > 0 {
            out.next_up()
        } else {
            out.next_down()
        };
    }
    out
}

#[test]
fn the_unit_is_the_gap_to_the_next_larger_magnitude_for_every_finite_value() {
    let edges = [
        0.0,
        -0.0,
        f64::from_bits(1),
        f64::MIN_POSITIVE.next_down(),
        f64::MIN_POSITIVE,
        f64::MIN_POSITIVE.next_up(),
        1.0_f64.next_down(),
        1.0,
        -1.0,
        1.7e9,
        two_to(53),
        f64::MAX.next_down(),
    ];
    let mut draws = Draws(7);
    let drawn = (0..200_000).map(|_| f64::from_bits(draws.next()));
    let mut checked = 0;
    for x in edges.into_iter().chain(drawn) {
        if !x.is_finite() || x.abs() == f64::MAX {
            continue;
        }
        assert_eq!(
            ulp_for_tests(x).to_bits(),
            (x.abs().next_up() - x.abs()).to_bits(),
            "{x:e}"
        );
        checked += 1;
    }
    assert!(checked > 190_000);
    // Finite where the next larger value is not: the unit of the top binade.
    assert_eq!(ulp_for_tests(f64::MAX), two_to(971));
    assert_eq!(ulp_for_tests(-f64::MAX), two_to(971));
    assert_eq!(ulp_for_tests(0.0), f64::from_bits(1));
}

#[test]
fn the_edge_of_the_tolerance_is_exact_to_one_unit_either_side() {
    // (target, duration, t): the elapsed form (target == duration) and the stored-expiry form,
    // near 0, at 1e6 s and at UNIX epoch time, where the unit term is the larger one.
    let cases = [
        (3.0, 3.0, 100.0),
        (0.3, 0.3, 1_000_000.3),
        (0.1, 0.1, 1.7e9),
        (600.0, 600.0, 1.7e9),
        (1_000_003.0, 3.0, 1_000_003.0),
        (1.7e9 + 60.0, 60.0, 1.7e9 + 60.0),
        (-99.7, 0.3, -99.7),
    ];
    for (target, duration, t) in cases {
        let scale = f64::max(f64::abs(t), f64::abs(target));
        let tolerance = (1e-9 * duration + 4.0 * (scale.next_up() - scale)).min(duration / 4.0);
        let at_the_edge = target - tolerance;
        let mut inside = 0;
        let mut outside = 0;
        for steps in -3..=3 {
            let value = stepped(at_the_edge, steps);
            // The gap is exact here: the value is within a factor of two of the target, or
            // the subtraction is of the kind the test's own arithmetic rounds the same way.
            let expected = target - value <= tolerance;
            assert_eq!(
                dwell_reached(value, target, duration, t),
                expected,
                "target {target} duration {duration} t {t} steps {steps}"
            );
            inside += u32::from(expected);
            outside += u32::from(!expected);
        }
        assert!(inside >= 3 && outside >= 3, "{target} {duration} {t}");
        // And never before: one unit past the target is reached with no tolerance at all.
        assert!(dwell_reached(target.next_up(), target, duration, t));
        assert!(dwell_reached(target, target, duration, t));
    }
}

#[test]
fn the_two_terms_are_added_and_the_cap_binds_below_sixteen_units() {
    // At epoch time with a 60 s dwell: 6e-8 from the duration and 4 * 2^-22 from the clock.
    let t = 1.7e9_f64;
    let unit = t.next_up() - t;
    let sum = 1e-9 * 60.0 + 4.0 * unit;
    assert!(dwell_reached(60.0 - sum, 60.0, 60.0, t));
    assert!(!dwell_reached(
        60.0 - sum - 60.0 * f64::EPSILON,
        60.0,
        60.0,
        t
    ));
    // Either term alone would not reach that value.
    assert!(60.0 - sum < 60.0 - 4.0 * unit && 60.0 - sum < 60.0 - 1e-9 * 60.0);
    // A dwell of eight units of the clock: the sum is over four units, the cap is two.
    let short = 8.0 * unit;
    for (units_short, reached) in [(1.0, true), (2.0, true), (3.0, false), (4.0, false)] {
        let target = t + short;
        let value = target - units_short * unit;
        assert_eq!(
            dwell_reached(value, target, short, value),
            reached,
            "{units_short} units short"
        );
    }
}

#[test]
fn a_dwell_just_armed_is_never_inside_its_own_tolerance() {
    // The tie that made the cap a quarter of the duration: `t + h` is the midpoint of 1 and
    // its upper neighbour, the sum rounds to 1, and the armed expiry is exactly `h / 2` away.
    let t = 1.0_f64.next_down();
    let h = f64::EPSILON;
    let t_next = t + h;
    assert_eq!(t_next, 1.0);
    assert_eq!(t_next - t, h / 2.0);
    assert_ne!(t_next + h, t_next);
    assert!(!dwell_reached(t, t_next, h, t));
    // Drawn `(t, h)` of both signs across 120 binades, the hold a few units of the clock: an
    // expiry the hold moved is never reached at the frame that armed it.
    let mut draws = Draws(883);
    let mut armed = 0;
    let mut at_half = 0;
    for _ in 0..400_000 {
        let bits = draws.next();
        let exponent = (bits % 121) as i32 - 60;
        let mantissa = 1.0 + (draws.next() >> 12) as f64 / (1_u64 << 52) as f64;
        let magnitude = match bits >> 61 {
            0 => two_to(exponent),
            1 => two_to(exponent).next_down(),
            2 => two_to(exponent).next_up(),
            _ => mantissa * two_to(exponent),
        };
        let t = if bits & (1 << 40) == 0 {
            magnitude
        } else {
            -magnitude
        };
        let unit = t.abs().next_up() - t.abs();
        let factor = [
            0.5, 0.75, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 31.0, 100.0,
        ][(draws.next() % 14) as usize];
        let h = factor * unit;
        let t_next = t + h;
        if t_next == t {
            continue;
        }
        armed += 1;
        assert!(t_next - t >= h / 2.0, "t {t:e} h {h:e}");
        at_half += u32::from(t_next - t == h / 2.0);
        assert!(!dwell_reached(t, t_next, h, t), "t {t:e} h {h:e}");
        assert!(!reference_reached(t, t_next, h, t), "t {t:e} h {h:e}");
    }
    assert!(armed > 300_000);
    // The tie is drawn, so the property is tested where a cap of half the duration breaks it.
    assert!(at_half > 100, "{at_half}");
}

#[test]
fn a_duration_that_is_not_positive_and_finite_takes_no_tolerance() {
    let exact = [
        0.0,
        -0.0,
        -1.0,
        -f64::MAX,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for duration in exact {
        for (target, t) in [(1.0, 1.0), (3.0, 100.0), (1.7e9, 1.7e9), (-5.0, -5.0)] {
            assert!(
                dwell_reached(target, target, duration, t),
                "{duration} {target}"
            );
            assert!(
                dwell_reached(target.next_up(), target, duration, t),
                "{duration} {target}"
            );
            // One unit short is inside every positive duration's tolerance at these scales
            // (the positive control below), and is not reached here.
            assert!(
                !dwell_reached(target.next_down(), target, duration, t),
                "{duration} {target}"
            );
        }
    }
    for (target, t) in [(1.0_f64, 1.0), (3.0, 100.0), (1.7e9, 1.7e9), (-5.0, -5.0)] {
        assert!(dwell_reached(target.next_down(), target, 1.0, t));
    }
}

#[test]
fn a_nan_or_infinite_operand_answers_as_the_exact_comparison_does() {
    let nan = f64::NAN;
    let inf = f64::INFINITY;
    assert!(!dwell_reached(nan, 1.0, 1.0, 1.0));
    assert!(!dwell_reached(1.0, nan, 1.0, 1.0));
    assert!(!dwell_reached(nan, nan, 1.0, 1.0));
    // A NaN frame time (the frame driver never passes one) leaves the target's own scale.
    assert!(dwell_reached(1.0_f64.next_down(), 1.0, 1.0, nan));
    assert!(!dwell_reached(0.5, 1.0, 1.0, nan));
    assert!(dwell_reached(1.0, 1.0, 1.0, nan));
    // An expiry that overflowed is never reached by a finite time; `+inf` reaches itself.
    assert!(!dwell_reached(f64::MAX, inf, 1.0, f64::MAX));
    assert!(dwell_reached(inf, inf, 1.0, 1.0));
    assert!(dwell_reached(inf, 1.0, 1.0, 1.0));
    assert!(!dwell_reached(-inf, 1.0, 1.0, 1.0));
    assert!(!dwell_reached(1.0_f64.next_down(), 1.0, 1.0, inf));
    assert!(!dwell_reached(1.0_f64.next_down(), 1.0, 1.0, -inf));
    // A gap that overflows is not a gap inside any tolerance.
    assert!(!dwell_reached(-f64::MAX, f64::MAX, f64::MAX, 0.0));
}

#[test]
fn the_sign_of_the_clock_and_of_the_target_does_not_change_the_unit() {
    let mut draws = Draws(2026);
    for _ in 0..50_000 {
        let duration = [0.1, 0.3, 1.0, 60.0, 600.0][(draws.next() % 5) as usize];
        let t = (draws.next() >> 11) as f64 / 4096.0;
        let short = (draws.next() % 64) as f64 * (t.next_up() - t) / 4.0;
        // The elapsed form: the answer does not depend on which side of zero the clock is.
        let value = duration - short;
        assert_eq!(
            dwell_reached(value, duration, duration, t),
            dwell_reached(value, duration, duration, -t)
        );
        // The stored-expiry form mirrored through zero: `-t` against `-target` is the same
        // gap at the same scale only when the roles swap, so compare with the reference.
        let target = -t;
        let frame = target - short;
        assert_eq!(
            dwell_reached(frame, target, duration, frame),
            reference_reached(frame, target, duration, frame),
            "t {t} short {short} duration {duration}"
        );
    }
}

/// Design note, section 2.4: on a negative clock the scale shrinks as time advances, so for
/// one dwell the answer is not monotone across a power of two. Pinned as documented behaviour.
#[test]
fn on_a_negative_clock_the_answer_can_fall_back_across_a_power_of_two() {
    let two_30 = two_to(30);
    let entry = -two_30 - 10.0 + 3.0 * two_to(-22);
    let frames = [-two_30, -two_30 + two_to(-23), -two_30 + two_to(-22)];
    let answers = frames.map(|t| dwell_reached(t - entry, 10.0, 10.0, t));
    assert_eq!(answers, [true, false, true]);
    // The same dwell mirrored onto a positive clock only ever turns true.
    let entry = two_30 - 10.0 - 3.0 * two_to(-23);
    let mut seen_true = false;
    for step in 0..64 {
        let t = two_30 - 16.0 * two_to(-23) + f64::from(step) * two_to(-23);
        let reached = dwell_reached(t - entry, 10.0, 10.0, t);
        assert!(reached || !seen_true, "step {step}");
        seen_true |= reached;
    }
    assert!(seen_true);
    // A frame step of four units of the frame time is enough for the answer to stay true
    // (`docs/host-responsibilities.md`): from the frame that passed, every later frame at
    // least that far on has passed too.
    let entry = -two_30 - 10.0 + 3.0 * two_to(-22);
    let unit = two_to(-22);
    for steps in 4..40 {
        let t = -two_30 + f64::from(steps) * unit / 2.0;
        if t - (-two_30) >= 4.0 * unit {
            assert!(dwell_reached(t - entry, 10.0, 10.0, t), "{steps}");
        }
    }
}

#[test]
fn subnormal_durations_and_times_are_handled_without_a_tolerance_of_their_own() {
    let unit = f64::from_bits(1);
    // The smallest durations: a quarter of them rounds to 0, so the comparison is exact.
    for duration in [unit, 2.0 * unit] {
        assert!(!dwell_reached(0.0, duration, duration, 0.0));
        assert!(dwell_reached(duration, duration, duration, 0.0));
    }
    // Eight units: the cap is two units, below the four of the unit term.
    let duration = 8.0 * unit;
    assert!(dwell_reached(6.0 * unit, duration, duration, 0.0));
    assert!(!dwell_reached(5.0 * unit, duration, duration, 0.0));
    // A subnormal target under an ordinary duration: the term in the duration reaches it.
    assert!(dwell_reached(0.0, 2.0 * unit, 1.0, 0.0));
    // A subnormal elapsed time is nowhere near an ordinary duration.
    assert!(!dwell_reached(unit, 1.0, 1.0, unit));
    assert!(!dwell_reached(f64::MIN_POSITIVE, 1.0, 1.0, 0.0));
}

#[test]
fn the_largest_frame_time_keeps_a_finite_tolerance() {
    // The frame driver's bound on |t|.
    let t = f64::MAX / 4.0;
    let unit = t.next_up() - t;
    assert!(unit.is_finite());
    // An ordinary hold cannot move this clock and is far inside one unit: exact.
    assert!(dwell_reached(t, t, 1.0, t));
    assert!(!dwell_reached(t.next_down(), t, 1.0, t.next_down()));
    // A duration of 64 units of that clock: four units are inside the tolerance, five are not
    // (the term in the duration is 6.4e-8 of a unit there).
    let duration = 64.0 * unit;
    assert!(dwell_reached(stepped(t, -4), t, duration, t));
    assert!(!dwell_reached(stepped(t, -5), t, duration, t));
    // The mirror image, a target at `-t` approached from below zero's side of it.
    let below = -stepped(t, -8);
    assert!(dwell_reached(stepped(below, -4), below, duration, below));
    assert!(!dwell_reached(stepped(below, -5), below, duration, below));
    // A duration of the clock's own size reaches a billionth of it early.
    assert!(dwell_reached(t - 0.9e-9 * t, t, t, t));
    assert!(!dwell_reached(t - 1.1e-9 * t, t, t, t));
    // At the very top the unit is still finite and nothing panics.
    assert!(dwell_reached(
        f64::MAX.next_down(),
        f64::MAX,
        f64::MAX,
        f64::MAX
    ));
    assert!(!dwell_reached(0.0, f64::MAX, f64::MAX, f64::MAX));
}

#[test]
fn the_helper_equals_the_rule_written_from_the_note_on_drawn_operands() {
    let mut draws = Draws(231);
    let mut reached = 0;
    let mut not_reached = 0;
    for _ in 0..400_000 {
        let duration = match draws.next() % 8 {
            0 => 0.0,
            1 => f64::from_bits(draws.next()),
            2 => two_to((draws.next() % 80) as i32 - 60),
            _ => [0.1, 0.2, 0.3, 1.0 / 3.0, 1.0, 3.0, 60.0, 600.0][(draws.next() % 8) as usize],
        };
        let t = match draws.next() % 6 {
            0 => 0.0,
            1 => 1_000_000.0 + (draws.next() % 100_000) as f64 * 0.1,
            2 => 1.7e9 + (draws.next() % 100_000) as f64 * 0.1,
            3 => -((draws.next() % 100_000) as f64) * 0.3,
            4 => f64::from_bits(draws.next()),
            _ => (draws.next() % 100_000) as f64 / 3.0,
        };
        let stored_expiry = draws.next() & 1 == 0;
        let target = if stored_expiry { t } else { duration };
        let short = (draws.next() % 40) as i32 - 8;
        let value = if draws.next().is_multiple_of(16) {
            f64::from_bits(draws.next())
        } else {
            stepped(target, -short)
        };
        let frame = if stored_expiry { value } else { t };
        let got = dwell_reached(value, target, duration, frame);
        assert_eq!(
            got,
            reference_reached(value, target, duration, frame),
            "value {value:e} target {target:e} duration {duration:e} t {frame:e}"
        );
        // Wherever the exact comparison is true, so is the rule.
        assert!(got || value.partial_cmp(&target).is_none_or(|order| order.is_lt()));
        reached += u32::from(got);
        not_reached += u32::from(!got);
    }
    assert!(
        reached > 50_000 && not_reached > 50_000,
        "{reached} {not_reached}"
    );
}

/// The cases this helper and the golden generator's own copy both answer. The generator links no
/// engine crate (the anti-tautology firewall), so the two copies of the rule are bound by data
/// both read: the same file, checked here and by `dwell::tests` in `tools/golden-gen`.
const SHARED_CASES: &str = include_str!("../../../tools/golden-gen/dwell_expiry_cases.txt");

/// One row of [`SHARED_CASES`]: `value`, `target`, `duration` and `t`, the expected answer and
/// the label.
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
        let ([value, target, duration, t], expected, label) = shared_case(line);
        assert_eq!(
            dwell_reached(value, target, duration, t),
            expected,
            "{label}"
        );
        assert_eq!(
            reference_reached(value, target, duration, t),
            expected,
            "the note's formula: {label}"
        );
        answers[usize::from(expected)] += 1;
    }
    assert!(answers[0] >= 12 && answers[1] >= 12, "{answers:?}");
}
