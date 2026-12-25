//! Frames through a ring sized for a declared period (`docs/design/declared-frame-period.md` §2,
//! §6 and §8). While every two consecutive gaps together last at least one declared period, the
//! outputs are bit-identical to an unbounded history, which `unbounded_history` keeps in a `Vec`
//! and computes without the ring. Closer frames coalesce: one warning for each window, the full
//! span kept, and an error of at most `range/(2n)` for `n` slots.

use super::declared_period::{declared, slots};
use super::{
    COALESCED_WORD, CapturingDiagnostics, HEAD_WORD, LEN_WORD, META_WORDS, Stream, init_region,
    real, tick_with_diag, unbounded_history,
};
use crate::reals_moving_average::DECLARED_PERIOD_WARNING;
use crate::tests::clocked_region::Region;
use crate::{Block, MovingAverage};

/// The inputs lie in `[-50, 50)`.
const RANGE: f64 = 100.0;

/// The given frame times with seeded inputs.
fn with_inputs(times: impl IntoIterator<Item = f64>, seed: u64) -> Vec<(f64, f64)> {
    let mut stream = Stream(seed);
    times
        .into_iter()
        .map(|t| (t, RANGE * stream.next() - RANGE / 2.0))
        .collect()
}

/// `n` frames `period` apart from `start`, each time computed from its index.
fn planned(start: f64, period: f64, n: u32) -> impl Iterator<Item = f64> {
    (0..n).map(move |k| start + period * f64::from(k))
}

/// What a run of one window showed.
struct Run {
    outputs: Vec<f64>,
    /// The text and the time of each warning.
    warnings: Vec<(String, f64)>,
    /// The most checkpoints the ring held after any frame.
    fullest: usize,
    region: Region,
}

fn run(block: &MovingAverage, steps: &[(f64, f64)]) -> Run {
    let diag = CapturingDiagnostics::default();
    let mut region = init_region(block);
    let mut fullest = 0;
    let mut outputs = Vec::with_capacity(steps.len());
    for &(t, u) in steps {
        outputs.push(real(&tick_with_diag(block, &mut region, t, u, &diag)));
        fullest = fullest.max(region[LEN_WORD] as usize);
        block.validate_state(&region, t, t).unwrap();
    }
    let warnings = diag
        .events
        .take()
        .into_iter()
        .map(|(_, text, t)| (text, t))
        .collect();
    Run {
        outputs,
        warnings,
        fullest,
        region,
    }
}

/// The retained checkpoints, oldest first.
fn checkpoints(region: &Region) -> Vec<(u64, u64)> {
    let capacity = (region.len() - META_WORDS) / 2;
    (0..region[LEN_WORD] as usize)
        .map(|logical| (region[HEAD_WORD] as usize + logical) % capacity)
        .map(|slot| {
            (
                region[META_WORDS + slot],
                region[META_WORDS + capacity + slot],
            )
        })
        .collect()
}

/// The first output that differs from the unbounded history in any bit, and the largest error.
fn deviation(outputs: &[f64], reference: &[f64]) -> (Option<usize>, f64) {
    assert_eq!(outputs.len(), reference.len());
    let pairs = || outputs.iter().zip(reference);
    (
        pairs().position(|(y, exact)| y.to_bits() != exact.to_bits()),
        pairs().fold(0.0, |worst: f64, (y, exact)| worst.max((y - exact).abs())),
    )
}

/// Require a run with no coalescing: every output and no warning. Returns the spare entries left
/// when the ring was fullest.
fn assert_exact(delta: f64, period: f64, steps: &[(f64, f64)], context: &str) -> usize {
    let block = declared(delta, period);
    let run = run(&block, steps);
    let (first, worst) = deviation(&run.outputs, &unbounded_history(delta, steps));
    assert!(
        first.is_none(),
        "{context}: delta {delta}, period {period}: output {first:?} differs, by up to {worst}"
    );
    assert_eq!(run.warnings, [], "{context}: delta {delta}");
    assert_eq!(run.region[COALESCED_WORD], 0, "{context}: delta {delta}");
    slots(&block) + 4 - run.fullest
}

/// Require a run that coalesces: one warning with the text of a declared period, at the first
/// frame less than `2r` after the one two before it and not after the first changed output; a ring
/// that never fills; and the bound on the error. Returns the largest error.
fn assert_coalesced_within_the_bound(delta: f64, period: f64, steps: &[(f64, f64)]) -> f64 {
    let block = declared(delta, period);
    let run = run(&block, steps);
    let (first, worst) = deviation(&run.outputs, &unbounded_history(delta, steps));
    let context = format!("delta {delta}, period {period}");
    let two_slots = 2.0 * block.geometry().resolution;
    // Until the first coalesce every frame with a time of its own is a checkpoint.
    let mut times: Vec<f64> = steps.iter().map(|step| step.0).collect();
    times.dedup();
    let close = times
        .windows(3)
        .find(|frames| frames[2] - frames[0] < two_slots)
        .map(|frames| frames[2])
        .expect("two short gaps");
    assert_eq!(
        run.warnings,
        [(DECLARED_PERIOD_WARNING.to_string(), close)],
        "{context}"
    );
    assert_eq!(run.region[COALESCED_WORD], 1, "{context}");
    if let Some(first) = first {
        assert!(close <= steps[first].0, "{context}: the warning came late");
    }
    assert!(
        run.fullest < slots(&block) + 4,
        "{context}: the ring filled"
    );
    let bound = RANGE / (2.0 * slots(&block) as f64);
    assert!(worst <= bound + 1e-9, "{context}: {worst} above {bound}");
    worst
}

#[test]
fn a_host_twice_as_fast_as_declared_equals_one_that_declared_nothing() {
    // Two real gaps are exactly one declared period. With one slot fewer, two slots are one period
    // as well, and the rounding of a frame time decides whether checkpoints coalesce.
    let cases = [(1800.0, 60.0, 0.1, 30.0), (60.0, 0.2, 0.0, 0.1)];
    let runs = cases.map(|(delta, period, start, real_period)| {
        let steps = with_inputs(planned(start, real_period, 6000), 7);
        (
            run(&MovingAverage::new(delta), &steps),
            run(&declared(delta, period), &steps),
        )
    });
    let changed = runs.each_ref().map(|(undeclared, sized)| {
        let pairs = undeclared.outputs.iter().zip(&sized.outputs);
        pairs.filter(|(a, b)| a.to_bits() != b.to_bits()).count()
    });
    assert_eq!(changed, [0, 0], "changed outputs of 6000 in each case");
    for (undeclared, sized) in runs {
        assert_eq!((undeclared.warnings, sized.warnings), (vec![], vec![]));
        assert_eq!(undeclared.region[..2], sized.region[..2]);
        assert_eq!(checkpoints(&undeclared.region), checkpoints(&sized.region));
        assert!(sized.region.len() < undeclared.region.len());
    }
}

#[test]
fn planned_frames_and_frames_off_their_plan_are_exact() {
    for (delta, period) in [(900.0, 150.0), (1800.0, 60.0), (45.0, 60.0), (60.0, 0.2)] {
        for (seed, off) in [(1, 0.0), (2, 0.25), (3, 0.45), (4, 0.5)] {
            let mut stream = Stream(seed);
            let times: Vec<f64> = planned(0.0, period, 2000)
                .map(|t| t + off * period * (2.0 * stream.next() - 1.0))
                .collect();
            assert_exact(delta, period, &with_inputs(times, 11), "off by a share");
        }
    }
}

#[test]
fn a_host_three_times_as_fast_warns_once_and_before_its_first_changed_output() {
    let steps = with_inputs(planned(0.0, 20.0, 1000), 7);
    let worst = assert_coalesced_within_the_bound(1800.0, 60.0, &steps);
    assert!(worst > 0.1, "coalescing has to show: {worst}");
    let run = run(&declared(1800.0, 60.0), &steps);
    // The third frame, at 40 s, replaces the checkpoint of 20 s. The window first starts between
    // 0 and 40 s one window later.
    assert_eq!(run.warnings[0].1, 40.0);
    let (first, _) = deviation(&run.outputs, &unbounded_history(1800.0, &steps));
    assert_eq!(steps[first.unwrap()].0, 1820.0);
}

#[test]
fn a_window_of_seven_real_frames_never_coalesces() {
    // The floor of 8 slots: at 7 frames in a window two gaps are more than two slots, at 9 less.
    let steps = with_inputs(planned(0.0, 20.0, 1000), 7);
    for period in [60.0, 600.0, 1e9] {
        assert_eq!(slots(&declared(140.0, period)), 8);
        assert_exact(140.0, period, &steps, "seven frames");
        assert_coalesced_within_the_bound(180.0, period, &steps);
    }
}

/// Seeded frame times from `start` with every two consecutive gaps together at least `period`, and
/// mostly exactly that: the closest frames a declared period allows. Among them are frames that
/// repeat a time, late frames and long gaps.
fn allowed_times(stream: &mut Stream, start: f64, period: f64, n: usize) -> Vec<f64> {
    let mut times = vec![start, start + period * stream.next()];
    while times.len() < n {
        let [.., before, last] = times[..] else {
            unreachable!("two times to begin with")
        };
        let earliest = last.max(before + period);
        let choice = stream.next();
        times.push(if choice < 0.8 {
            earliest
        } else if choice < 0.9 {
            // Shifts the split of the period between the two gaps, down to a gap of zero.
            before + period * (1.0 + stream.next())
        } else if choice < 0.99 {
            earliest + period * stream.next()
        } else {
            earliest + period * 60.0 * stream.next()
        });
        let end = times.len() - 1;
        times[end] = times[end].max(last);
    }
    times
}

const WINDOWS: [(f64, f64); 9] = [
    (900.0, 150.0),
    (7200.0, 150.0),
    (1800.0, 60.0),
    (3600.0, 60.0),
    (45.0, 60.0),
    (240.0, 60.0),
    (60.0, 0.2),
    (7.3, 1.1),
    (0.5, 0.001),
];

#[test]
fn every_allowed_history_equals_an_unbounded_one() {
    let mut fewest_spare = usize::MAX;
    let (mut pairs, mut on_the_limit) = (0, 0);
    for (window, &(delta, period)) in WINDOWS.iter().enumerate() {
        for (clock, start) in [0.0, -5.0e4, 1.8e9].into_iter().enumerate() {
            for seed in 1..=6 {
                let mut stream = Stream(1000 * seed + 10 * window as u64 + clock as u64);
                let times = allowed_times(&mut stream, start, period, 1500);
                for frames in times.windows(3) {
                    let two_gaps = frames[2] - frames[0];
                    pairs += 1;
                    on_the_limit += usize::from((two_gaps / period - 1.0).abs() < 1e-3);
                }
                let steps = with_inputs(times, seed);
                let spare = assert_exact(delta, period, &steps, &format!("from {start}"));
                fewest_spare = fewest_spare.min(spare);
            }
        }
    }
    // The histories press on the limit, and the ring still has two of its entries to spare.
    assert!(on_the_limit * 10 > pairs * 6, "{on_the_limit} of {pairs}");
    assert!(fewest_spare >= 2, "{fewest_spare} spare entries");
}

#[test]
fn a_late_frame_an_extra_frame_and_a_long_gap_are_exact() {
    for (delta, period) in WINDOWS {
        let plan = |k: u32| period * f64::from(k);
        for share in [1e-9, 0.1, 0.5, 0.9, 1.0] {
            // A share of the period after frame `k`; a whole one is the time of the next frame.
            let after = |k: u32| (plan(k) + share * period).min(plan(k + 1));
            // Every tenth frame is late, by up to the whole period.
            let late = (0..1500).map(|k| if k % 10 == 9 { after(k) } else { plan(k) });
            assert_exact(delta, period, &with_inputs(late, 5), "late frame");
            // One extra frame after every other planned one.
            let extra = (0..1000).flat_map(|k| {
                let between = (k % 2 == 1).then_some(after(k));
                [Some(plan(k)), between].into_iter().flatten()
            });
            assert_exact(delta, period, &with_inputs(extra, 6), "extra frame");
        }
        // Nothing for longer than the window, twice.
        let pause = 2.0 * delta + 3.0 * period;
        let gap = (0..1500).map(|k| plan(k) + pause * f64::from(k / 500));
        assert_exact(delta, period, &with_inputs(gap, 8), "long gap");
    }
}

#[test]
fn a_backlog_of_frames_warns_once_and_keeps_the_error_bound() {
    for (delta, period) in WINDOWS {
        // Planned frames, and twice twelve frames within one period.
        let backlog = (0..1200).flat_map(|k| {
            let burst = if k == 100 || k == 700 { 12 } else { 1 };
            (0..burst).map(move |j| period * (f64::from(k) + f64::from(j) / 12.0))
        });
        assert_coalesced_within_the_bound(delta, period, &with_inputs(backlog, 9));
    }
}

#[test]
fn dense_frames_never_fill_the_ring_and_keep_the_error_bound() {
    for (delta, period) in WINDOWS {
        for (seed, densest) in [(21, 0.5), (22, 0.1), (23, 0.02)] {
            let mut stream = Stream(seed);
            let mut t = 0.0;
            let times: Vec<f64> = (0..4000)
                .map(|_| {
                    t += densest * period * stream.next();
                    t
                })
                .collect();
            // Enough frames to pass the first window, or there is nothing to change.
            let full = t > 2.0 * delta;
            let worst = assert_coalesced_within_the_bound(delta, period, &with_inputs(times, seed));
            assert!(worst > 0.0 || !full, "delta {delta}, period {period}");
        }
    }
}

#[test]
fn each_window_of_a_model_gives_its_own_single_warning() {
    // The four windows of one library rule on one clock, three times as fast as declared.
    let steps = with_inputs(planned(0.0, 50.0, 1000), 3);
    let warnings: Vec<_> = [900.0, 900.0, 7200.0, 7200.0]
        .into_iter()
        .flat_map(|delta| run(&declared(delta, 150.0), &steps).warnings)
        .collect();
    let expected = (DECLARED_PERIOD_WARNING.to_string(), 100.0);
    assert_eq!(warnings, vec![expected; 4]);
}

#[test]
fn after_the_first_warning_later_coalescing_is_silent_also_in_a_restored_state() {
    // Planned frames with two extra ones, which coalesce once and change no output, for two hours.
    // Then the host goes to 20 s frames, and outputs change.
    let mut times: Vec<f64> = planned(0.0, 60.0, 125).collect();
    times.extend([245.0, 250.0]);
    times.sort_by(f64::total_cmp);
    let quiet = times.len();
    let last = times[quiet - 1];
    times.extend((1..=300).map(|k| last + 20.0 * f64::from(k)));
    let steps = with_inputs(times, 17);
    let block = declared(1800.0, 60.0);
    let whole = run(&block, &steps);
    assert_eq!(
        whole.warnings,
        [(DECLARED_PERIOD_WARNING.to_string(), 250.0)]
    );
    let exact = unbounded_history(1800.0, &steps);
    assert_eq!(
        deviation(&whole.outputs[..quiet], &exact[..quiet]),
        (None, 0.0)
    );
    let (first, worst) = deviation(&whole.outputs, &exact);
    assert!(first.is_some() && worst > 0.1, "{worst}");

    // The state words of the quiet part, taken up by a block built anew.
    let before = run(&block, &steps[..quiet]).region;
    let resumed = declared(1800.0, 60.0);
    let mut restored = Region::after(before.to_vec(), before.time());
    let diag = CapturingDiagnostics::default();
    for (&(t, u), want) in steps.iter().zip(&whole.outputs).skip(quiet) {
        let y = real(&tick_with_diag(&resumed, &mut restored, t, u, &diag));
        assert_eq!(y.to_bits(), want.to_bits(), "t={t}");
    }
    assert_eq!(restored, whole.region);
    assert!(diag.events.borrow().is_empty(), "no second warning");
}
