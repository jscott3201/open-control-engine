//! The frame-clock sweeps of the pulse lattice (issue #910), shared by the tests of
//! `Sources.Pulse` (`source_pulse_tests.rs`) and of `VariablePulse`'s cycle window
//! (`logical_variable_pulse_tests.rs`).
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

use crate::logical::SAMPLE_INDEX_EPS;
use crate::math;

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
        let rejected = |tolerance: f64| {
            let x = (t - anchor) / period + tolerance;
            x - math::floor(x) < width
        };
        self.frames += 1;
        self.exact_floor += usize::from(rejected(0.0) != expected);
        self.index_tolerance_alone += usize::from(rejected(SAMPLE_INDEX_EPS) != expected);
    }

    /// Whether a rejected rule's `count` is at least a quarter of a percent of the frames: the
    /// float-exact port of these sweeps measured 0.5 to 0.9 percent where each rule fails.
    pub(crate) fn is_a_share(&self, count: usize) -> bool {
        count * 400 >= self.frames
    }
}
