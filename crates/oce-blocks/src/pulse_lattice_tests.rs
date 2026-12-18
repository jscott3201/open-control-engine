//! The pulse lattice rule itself (`pulse_lattice.rs`; issue #910,
//! `docs/design/dwell-expiry-tolerance.md` section 4.2): the table both copies of the rule answer,
//! agreement with the note's formula on drawn operands of every class, a period that is not finite
//! and positive, exact lattice instants at every magnitude, the cost bound, and the cap on narrow
//! stretches.
//!
//! [`reference_high`] restates the rule from the note's formula with `f64::next_up` for the unit
//! and `f64::min` for the minimum, where the helper reads the exponent field and compares.
//!
//! The file also holds the frame-clock sweeps shared by the tests of `Sources.Pulse`
//! (`source_pulse_tests.rs`) and of `VariablePulse`'s cycle window
//! (`logical_variable_pulse_tests.rs`), from [`TICKS_PER_SECOND`] on.
//!
//! Time is counted in ticks of 1/30 s, so every frame period of a sweep (0.1, 0.2, 0.3 and 1/3 s)
//! and every cell period is a whole number of ticks, and every edge of a pulse falls on a whole
//! frame. The oracle is integer arithmetic on the frame index: with `F` frames to a cell, the
//! first `W` of them high, frame `k` of a run whose cells start at frame `offset` is high when
//! `(k - offset) mod F < W`, rising edge inclusive and falling edge exclusive.
//!
//! A run hands the block the frame times a host clock produces: the nearest `f64` to each
//! instant, `t0 + k * dt` with both terms rounded first, or `k * dt` on a grid from zero. None of
//! them can hold an instant of a 0.1 s or 1/3 s clock exactly. A host that adds its period
//! (`t += dt`) drifts further with every frame, and only near time zero does that stay inside the
//! tolerance; the tests assert no more than that for it.
//!
//! Each sweep also counts the frames two rejected rules read wrong on the same sample: the plain
//! floor of `(t - anchor) / period`, with no tolerance, and the `1e-9` index tolerance alone,
//! without the clock-unit term. A sweep that neither rejected rule misreads would not test the
//! rule, so the tests require each to misread a share of the frames where it fails: the plain
//! floor near time zero, the index tolerance alone at large magnitudes. (The predicates before
//! issue #910 compared the frame time raw against cell edges rounded to six decimals; the
//! regression tests pin the frames they read late.)

use crate::dwell_tests::{Draws, two_to};
use crate::math;
fn pulse_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    crate::pulse_lattice::pulse_high_with_probe(t, anchor, period, width, Default::default())
}
use crate::sample_lattice::RELATIVE;

/// The rule as the design note writes it, independent of the helper's arithmetic: with
/// `tol = min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, width / 4, (1 - width) / 4)` and
/// `x = (t - anchor) / period + tol`, high when `x - floor(x) < width`; low for a `t` or an
/// `anchor` that is not finite and for a `period` that is not finite and positive.
fn reference_high(t: f64, anchor: f64, period: f64, width: f64) -> bool {
    if !(t.is_finite() && anchor.is_finite() && period.is_finite() && period > 0.0) {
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

    // Any bit pattern for the time, the anchor and the period, NaN, the infinities and negative
    // periods included: the helper is total and still the formula.
    for _ in 0..200_000 {
        let t = f64::from_bits(draws.next());
        let anchor = f64::from_bits(draws.next());
        let period = f64::from_bits(draws.next());
        let width = (draws.next() >> 11) as f64 / two_to(53);
        if width <= 0.0 {
            continue;
        }
        assert_eq!(
            pulse_high(t, anchor, period, width),
            reference_high(t, anchor, period, width),
            "t {t:e}, anchor {anchor:e}, period {period:e}, width {width}"
        );
    }
}

#[test]
fn a_period_that_is_not_finite_and_positive_reads_low() {
    // VariablePulse's adjusted period, max(period, 2.02 * minTruFalHol), is +inf for a hold above
    // about 8.9e307 s. Unguarded, the quotient would be 0 there and every frame high; the source's
    // cycle is false (its integer((time-t0)/period)*period is 0 * inf, NaN), and so is the helper.
    // Each frame below reads high under a period of 1 s.
    let frames = [(0.0, 0.0), (1.0, 0.0), (-2.0, 7.0), (1.7e9, 1.7e9)];
    for (t, anchor) in frames {
        assert!(pulse_high(t, anchor, 1.0, 0.5), "t {t}, anchor {anchor}");
    }
    let periods = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        0.0,
        -0.0,
        -1.0,
        -f64::MIN_POSITIVE,
    ];
    for period in periods {
        for (t, anchor) in frames {
            assert!(
                !pulse_high(t, anchor, period, 0.5),
                "t {t}, anchor {anchor}, period {period}"
            );
            assert!(
                !reference_high(t, anchor, period, 0.5),
                "the note's formula"
            );
        }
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

/// Ticks per second of the sweeps' integer time base.
pub(crate) const TICKS_PER_SECOND: i64 = 30;

/// The frame periods in ticks: 0.1, 0.2, 0.3 and 1/3 s.
const FRAME_TICKS: [i64; 4] = [3, 6, 9, 10];

/// The cell periods in ticks: 0.3, 0.6, 0.9, 1.2, 1.5, 2.1 and 60 s, then 2/3, 1, 4/3 and 2 s.
const CELL_TICKS: [i64; 11] = [9, 18, 27, 36, 45, 63, 1800, 20, 30, 40, 60];

/// The widths, as a numerator and a denominator: 1/2, 1/3, 1/4 and 1/10.
const WIDTHS: [(i64, i64); 4] = [(1, 2), (1, 3), (1, 4), (1, 10)];

/// Starts near time zero, in ticks: 0 s and -7.5 s.
pub(crate) const NEAR_ZERO_STARTS: [i64; 2] = [0, -225];

/// Starts at large magnitudes of time, in ticks: a year (31,536,000 s), 1e9 + 0.7 s and 1.7e9 s,
/// each on both sides of zero. One unit in the last place there is 3.7e-9, 1.2e-7 and 2.4e-7 s.
pub(crate) const LARGE_STARTS: [i64; 6] = [
    946_080_000,
    30_000_000_021,
    51_000_000_000,
    -946_080_000,
    -30_000_000_021,
    -51_000_000_000,
];

/// One pulse train on the sweep's tick base: frames of `frame_ticks`, cells of `cell_ticks`,
/// `frames_per_cell` frames to a cell and the first `high_frames` of them high.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lattice {
    /// The frame period in ticks.
    pub(crate) frame_ticks: i64,
    /// The cell period in ticks.
    pub(crate) cell_ticks: i64,
    /// `F`: frames to a cell.
    pub(crate) frames_per_cell: i64,
    /// `W`: high frames at the start of each cell, `0 < W < F`.
    pub(crate) high_frames: i64,
}

impl Lattice {
    /// The cell period in seconds, the nearest `f64`.
    pub(crate) fn period(self) -> f64 {
        self.cell_ticks as f64 / TICKS_PER_SECOND as f64
    }

    /// The high fraction `W / F`, the nearest `f64` (the same value as the authored fraction).
    pub(crate) fn width(self) -> f64 {
        self.high_frames as f64 / self.frames_per_cell as f64
    }

    /// The frames of one run: three cells and a margin, at most 1230 (two cells of 60 s at 0.1 s).
    pub(crate) fn frames(self) -> i64 {
        (3 * self.frames_per_cell + 30).min(1230)
    }

    /// The frames, counted from a run's first, at which the sweeps start a cell: the first frame,
    /// the falling edge's and the last of a cell.
    pub(crate) fn offsets(self) -> Vec<i64> {
        let mut offsets = vec![0, self.high_frames, self.frames_per_cell - 1];
        offsets.sort_unstable();
        offsets.dedup();
        offsets
    }

    /// The oracle: whether frame `k` is high when cells start at frame `offset`.
    pub(crate) fn oracle(self, k: i64, offset: i64) -> bool {
        (k - offset).rem_euclid(self.frames_per_cell) < self.high_frames
    }
}

/// Every lattice of the sweep: each frame period, cell period and width for which a cell is a
/// whole number of frames and its high stretch a whole number of them (44 lattices).
pub(crate) fn lattices() -> Vec<Lattice> {
    let mut out = Vec::new();
    for frame_ticks in FRAME_TICKS {
        for cell_ticks in CELL_TICKS {
            if cell_ticks % frame_ticks != 0 {
                continue;
            }
            let frames_per_cell = cell_ticks / frame_ticks;
            for (numerator, denominator) in WIDTHS {
                if frames_per_cell * numerator % denominator != 0 {
                    continue;
                }
                let high_frames = frames_per_cell * numerator / denominator;
                if 0 < high_frames && high_frames < frames_per_cell {
                    out.push(Lattice {
                        frame_ticks,
                        cell_ticks,
                        frames_per_cell,
                        high_frames,
                    });
                }
            }
        }
    }
    assert_eq!(out.len(), 44, "the sweep's lattices");
    out
}

/// How a host clock produces the time of frame `k` of a run starting at tick `start`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Clock {
    /// `fl(start) + fl(k * dt)`: the start and the offset rounded, then their sum.
    Product,
    /// The nearest `f64` to the instant, `(start + k * frame) / 30` in whole ticks.
    Nearest,
    /// `(start / frame + k) * dt`: a grid from time zero; only where the start is on it.
    Grid,
}

impl Clock {
    /// The frame times of `frames` frames from tick `start`, or `None` for a grid the start is not
    /// on.
    pub(crate) fn times(self, start: i64, frame_ticks: i64, frames: i64) -> Option<Vec<f64>> {
        let ticks = TICKS_PER_SECOND as f64;
        let dt = frame_ticks as f64 / ticks;
        let origin = start as f64 / ticks;
        if matches!(self, Clock::Grid) && start % frame_ticks != 0 {
            return None;
        }
        Some(
            (0..frames)
                .map(|k| match self {
                    Clock::Product => origin + k as f64 * dt,
                    Clock::Nearest => (start + k * frame_ticks) as f64 / ticks,
                    Clock::Grid => (start / frame_ticks + k) as f64 * dt,
                })
                .collect(),
        )
    }
}

/// One run of a sweep: a lattice, a clock, a start in ticks and the frame times.
#[derive(Debug)]
pub(crate) struct Run {
    /// The pulse train.
    pub(crate) lattice: Lattice,
    /// The host clock.
    pub(crate) clock: Clock,
    /// The first frame's instant, in ticks.
    pub(crate) start: i64,
    /// The frame times the clock hands the block.
    pub(crate) times: Vec<f64>,
}

/// Every run from `starts`: each lattice on each clock that can start there.
pub(crate) fn runs(starts: &[i64]) -> Vec<Run> {
    let mut out = Vec::new();
    for lattice in lattices() {
        for &start in starts {
            for clock in [Clock::Product, Clock::Nearest, Clock::Grid] {
                if let Some(times) = clock.times(start, lattice.frame_ticks, lattice.frames()) {
                    out.push(Run {
                        lattice,
                        clock,
                        start,
                        times,
                    });
                }
            }
        }
    }
    out
}

/// The frames of a sweep and how many each rejected rule reads wrong.
#[derive(Debug, Default)]
pub(crate) struct Misreads {
    /// Frames the sweep checked against the oracle.
    pub(crate) frames: usize,
    /// Frames the plain floor of `(t - anchor) / period` reads wrong.
    pub(crate) exact_floor: usize,
    /// Frames the `1e-9` index tolerance alone reads wrong.
    pub(crate) index_tolerance_alone: usize,
}

impl Misreads {
    /// Counts, for frame `t` on the lattice anchored at `anchor`, whether each rejected rule
    /// disagrees with the oracle's `expected`.
    pub(crate) fn count(&mut self, t: f64, anchor: f64, lattice: Lattice, expected: bool) {
        let (period, width) = (lattice.period(), lattice.width());
        self.count_by(expected, |tolerance| {
            let x = (t - anchor) / period + tolerance;
            x - math::floor(x) < width
        });
    }

    /// Counts whether each rejected rule disagrees with the oracle's `expected`, with
    /// `rejected(tolerance)` the answer of the rule under test at that fixed tolerance in cells.
    pub(crate) fn count_by(&mut self, expected: bool, rejected: impl Fn(f64) -> bool) {
        self.frames += 1;
        self.exact_floor += usize::from(rejected(0.0) != expected);
        self.index_tolerance_alone += usize::from(rejected(RELATIVE) != expected);
    }

    /// Whether a rejected rule's `count` is at least a quarter of a percent of the frames: the
    /// float-exact port of these sweeps measured 0.5 to 0.9 percent where each rule fails.
    pub(crate) fn is_a_share(&self, count: usize) -> bool {
        count * 400 >= self.frames
    }
}
