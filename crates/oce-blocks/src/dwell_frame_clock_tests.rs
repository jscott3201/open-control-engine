//! The dwell-time classes on frame clocks that cannot hold their instants exactly (issue #883,
//! `docs/design/dwell-expiry-tolerance.md`, section 4): each adopting class, driven through its
//! registered block, gives frame for frame the trace it gives on an exact clock, at 0.1 s,
//! 0.3 s and 1/3 s frames, from 0 s, 1e6 s and UNIX epoch time, on three ways of writing the
//! clock. Under the exact comparison these classes fired one frame late on most of these
//! clocks, so trace equality here is "never late"; it is "never early" as well, since a dwell
//! of `n` frames on the exact clock ends at frame `n` and not before.

use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{Block, NoopDiagnostics, lookup};
use crate::tests::clocked_region::Region;

/// How a host writes the instants of one frame clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Clock {
    /// The nearest `f64` to the real instant `t0 + k * num / den`.
    Nearest,
    /// `t0 + k * p`, with `p` the nearest `f64` to the period.
    Product,
    /// `p` added `k` times to `t0`.
    Summed,
}

/// A frame period of `num / den` seconds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grid {
    pub(crate) num: u64,
    pub(crate) den: u64,
}

impl Grid {
    fn period(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// The authored duration of `frames` frame periods: the nearest `f64` to the real value.
    pub(crate) fn duration(self, frames: u64) -> f64 {
        (frames * self.num) as f64 / self.den as f64
    }

    pub(crate) fn instants(self, clock: Clock, t0: u64, frames: usize) -> Vec<f64> {
        let p = self.period();
        match clock {
            Clock::Nearest => (0..frames as u64)
                .map(|k| (t0 * self.den + k * self.num) as f64 / self.den as f64)
                .collect(),
            Clock::Product => (0..frames).map(|k| t0 as f64 + k as f64 * p).collect(),
            Clock::Summed => (0..frames)
                .scan(t0 as f64, |time, _| {
                    let now = *time;
                    *time += p;
                    Some(now)
                })
                .collect(),
        }
    }
}

const TENTH: Grid = Grid { num: 1, den: 10 };
const THREE_TENTHS: Grid = Grid { num: 3, den: 10 };
const THIRD: Grid = Grid { num: 1, den: 3 };
/// The control: every instant and every duration is exact.
const HALF: Grid = Grid { num: 1, den: 2 };

fn params(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

fn make(class: &str, table: &ParamTable) -> (Box<dyn Block>, Region) {
    let block = (lookup(class).expect("registered").make)(table);
    let region = Region::seeded(block.as_ref(), table);
    (block, region)
}

fn tick(block: &dyn Block, region: &mut Region, t: f64, inputs: &[Value]) -> Vec<Value> {
    let diag = NoopDiagnostics;
    let cx = region.ctx(t, &diag);
    let mut out = Vec::new();
    block.emit_from_state(&cx, inputs, region, &mut |_, value| out.push(value));
    block.update_state(&cx, inputs, region);
    region.accept(t);
    out
}

fn boolean(value: &Value) -> bool {
    matches!(value, Value::Boolean(true))
}

/// One way of driving one class so that a dwell of `frames` frame periods ends again and again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drive {
    /// `Integers.Stage` with a hold of the dwell, on an input that crosses a threshold a frame.
    Stage,
    /// `Logical.Timer` with a threshold of the dwell; `u` drops for a frame once `passed`.
    Timer,
    /// `Logical.TrueDelay` with a delay of the dwell; `u` drops for a frame once `y`.
    TrueDelay,
    /// `Logical.TrueFalseHold` with both holds the dwell; `u` is always the opposite of `y`.
    TrueFalseHold,
    /// `Logical.TimerAccumulating` with a threshold of the dwell, reset a frame after `passed`.
    TimerAccumulatingThreshold,
    /// `Logical.TimerAccumulating` accumulating exactly the dwell, then `u` dropped for two
    /// frames and raised: the rising edge must find the threshold reached.
    TimerAccumulatingEdge,
    /// `Logical.TrueHoldWithReset` with a duration of the dwell, pulsed whenever `y` is false.
    TrueHoldWithReset,
    /// `Logical.VariablePulse` with a minimum hold of the dwell on a width of 0 or 1 (no
    /// cycle window), always the opposite of `y`.
    VariablePulseHold,
    /// `Logical.Proof` with a debounce of one frame and a feedback window (`feedbackDelay`
    /// plus `debounce`) of the dwell, two frames at the least. Each cycle a debounce delay
    /// validates a measurement that disagrees, then the setpoint falls on a valid measurement
    /// that agrees and the measurement turns unstable a frame later: the setpoint's delay ends
    /// one frame before the inner timer and alone latches `yLocTru` there.
    ProofDelays,
    /// `Logical.Proof` with a feedback window of the dwell and a measurement that never
    /// settles for a stretch, so the inner timer decides.
    ProofTimer,
}

pub(crate) const DRIVES: [Drive; 10] = [
    Drive::Stage,
    Drive::Timer,
    Drive::TrueDelay,
    Drive::TrueFalseHold,
    Drive::TimerAccumulatingThreshold,
    Drive::TimerAccumulatingEdge,
    Drive::TrueHoldWithReset,
    Drive::VariablePulseHold,
    Drive::ProofDelays,
    Drive::ProofTimer,
];

const STAGE_INPUT: [f64; 7] = [0.0625, 0.4375, 0.8125, 0.3125, 0.6875, 0.1875, 0.5625];

/// The discrete outputs of every frame of `times`, the class driven by `drive` with a dwell of
/// `frames` periods of `grid`. Real outputs (an elapsed time) are left out: they differ between
/// clocks by construction.
pub(crate) fn trace(drive: Drive, grid: Grid, frames: u64, times: &[f64]) -> Vec<u8> {
    let dwell = grid.duration(frames);
    let n = frames as usize;
    let mut out = Vec::with_capacity(times.len());
    match drive {
        Drive::Stage => {
            let table = params(&[
                ("n", Value::Integer(8)),
                ("holdDuration", Value::Real(dwell)),
                ("pre_y_start", Value::Integer(0)),
            ]);
            let (block, mut region) = make("CDL.Integers.Stage", &table);
            for (k, t) in times.iter().enumerate() {
                let u = Value::Real(STAGE_INPUT[k % 7]);
                let y = tick(block.as_ref(), &mut region, *t, &[u]);
                let Value::Integer(stage) = y[0] else {
                    panic!("Stage emits an Integer")
                };
                out.push(u8::try_from(stage).expect("a stage in 0..=8"));
            }
        }
        Drive::Timer | Drive::TrueDelay => {
            let (block, mut region, port) = if drive == Drive::Timer {
                let (block, region) =
                    make("CDL.Logical.Timer", &params(&[("t", Value::Real(dwell))]));
                (block, region, 1)
            } else {
                let table = params(&[("delayTime", Value::Real(dwell))]);
                let (block, region) = make("CDL.Logical.TrueDelay", &table);
                (block, region, 0)
            };
            let mut pause = true;
            for t in times {
                let u = !pause;
                let y = tick(block.as_ref(), &mut region, *t, &[Value::Boolean(u)]);
                pause = boolean(&y[port]);
                out.push(u8::from(pause));
            }
        }
        Drive::TrueFalseHold => {
            let table = params(&[("trueHoldDuration", Value::Real(dwell))]);
            let (block, mut region) = make("CDL.Logical.TrueFalseHold", &table);
            let mut y = false;
            for (k, t) in times.iter().enumerate() {
                let u = k > 0 && !y;
                y = boolean(&tick(block.as_ref(), &mut region, *t, &[Value::Boolean(u)])[0]);
                out.push(u8::from(y));
            }
        }
        Drive::TimerAccumulatingThreshold => {
            let table = params(&[("t", Value::Real(dwell))]);
            let (block, mut region) = make("CDL.Logical.TimerAccumulating", &table);
            let mut pause = true;
            for t in times {
                let inputs = [Value::Boolean(!pause), Value::Boolean(pause)];
                let y = tick(block.as_ref(), &mut region, *t, &inputs);
                pause = boolean(&y[1]) && !pause;
                out.push(u8::from(boolean(&y[1])));
            }
        }
        Drive::TimerAccumulatingEdge => {
            let table = params(&[("t", Value::Real(dwell))]);
            let (block, mut region) = make("CDL.Logical.TimerAccumulating", &table);
            // A cycle of n + 8 frames: reset, n + 1 frames of `u` (the dwell accumulates over
            // the last n of them), two frames without, then `u` again.
            for (k, t) in times.iter().enumerate() {
                let phase = k % (n + 8);
                let u = (1..=n + 1).contains(&phase) || phase >= n + 4;
                let inputs = [Value::Boolean(u), Value::Boolean(phase == 0)];
                let y = tick(block.as_ref(), &mut region, *t, &inputs);
                out.push(u8::from(boolean(&y[1])));
            }
        }
        Drive::TrueHoldWithReset => {
            let table = params(&[("duration", Value::Real(dwell))]);
            let (block, mut region) = make("CDL.Logical.TrueHoldWithReset", &table);
            let mut y = false;
            for t in times {
                let inputs = [Value::Boolean(!y), Value::Boolean(false)];
                y = boolean(&tick(block.as_ref(), &mut region, *t, &inputs)[0]);
                out.push(u8::from(y));
            }
        }
        Drive::VariablePulseHold => {
            let table = params(&[
                ("period", Value::Real(4.0 * dwell)),
                ("minTruFalHol", Value::Real(dwell)),
            ]);
            let (block, mut region) = make("CDL.Logical.VariablePulse", &table);
            let mut y = false;
            for t in times {
                let u = Value::Real(if y { 0.0 } else { 1.0 });
                y = boolean(&tick(block.as_ref(), &mut region, *t, &[u])[0]);
                out.push(u8::from(y));
            }
        }
        Drive::ProofDelays | Drive::ProofTimer => {
            let window = proof_window_frames(n);
            let table = if drive == Drive::ProofDelays {
                params(&[
                    ("debounce", Value::Real(grid.duration(1))),
                    (
                        "feedbackDelay",
                        Value::Real(grid.duration(window as u64 - 1)),
                    ),
                ])
            } else {
                params(&[
                    ("debounce", Value::Real(0.0)),
                    ("feedbackDelay", Value::Real(dwell)),
                ])
            };
            let (block, mut region) = make("CDL.Logical.Proof", &table);
            let cycle = if drive == Drive::ProofDelays {
                window + 9
            } else {
                2 * n + 12
            };
            for (k, t) in times.iter().enumerate() {
                let phase = k % cycle;
                let (u_s, u_m) = if drive == Drive::ProofDelays {
                    // Three frames agreeing, two with the measurement false, then the
                    // setpoint false: one frame agreeing and the measurement flipping after.
                    (phase < 5, phase < 3 || (phase > 5 && phase % 2 == 0))
                } else {
                    // The measurement flips every frame for n + 4 frames, then agrees.
                    (true, phase >= n + 4 || phase % 2 == 0)
                };
                let inputs = [Value::Boolean(u_s), Value::Boolean(u_m)];
                let y = tick(block.as_ref(), &mut region, *t, &inputs);
                out.push(u8::from(boolean(&y[0])) | (u8::from(boolean(&y[1])) << 1));
            }
        }
    }
    out
}

/// The feedback window of [`Drive::ProofDelays`] in frames: the dwell, and two frames at the
/// least (a debounce of one frame and a feedback delay of one).
fn proof_window_frames(frames: usize) -> usize {
    frames.max(2)
}

/// The number of frames at which the trace differs from the frame before.
fn changes(trace: &[u8]) -> usize {
    trace.windows(2).filter(|pair| pair[0] != pair[1]).count()
}

const FRAMES: usize = 480;

#[test]
fn every_adopting_class_gives_the_exact_clocks_trace_on_clocks_that_round() {
    let mut compared = 0;
    for drive in DRIVES {
        for frames in [1_u64, 3, 10] {
            let exact = trace(
                drive,
                HALF,
                frames,
                &HALF.instants(Clock::Nearest, 0, FRAMES),
            );
            // Not vacuous: the dwell ends many times within the trace.
            assert!(
                changes(&exact) >= 20,
                "{drive:?} {frames}: {}",
                changes(&exact)
            );
            for grid in [TENTH, THREE_TENTHS, THIRD] {
                for clock in [Clock::Nearest, Clock::Product, Clock::Summed] {
                    for t0 in [0_u64, 1_000_000, 1_700_000_000] {
                        let times = grid.instants(clock, t0, FRAMES);
                        assert_eq!(
                            trace(drive, grid, frames, &times),
                            exact,
                            "{drive:?}, {frames} frames of {}/{} s, {clock:?} clock from {t0} s",
                            grid.num,
                            grid.den
                        );
                        compared += 1;
                    }
                }
            }
        }
    }
    assert_eq!(compared, 10 * 3 * 27);
}

/// The frames from arming to firing on the exact clock, class by class: the anchor that makes
/// the comparison above a statement about the authored duration.
#[test]
fn on_an_exact_clock_a_dwell_of_n_frames_ends_n_frames_after_it_is_armed() {
    for frames in [1_usize, 3, 10] {
        let times = HALF.instants(Clock::Nearest, 0, FRAMES);
        let of = |drive| trace(drive, HALF, frames as u64, &times);
        // `u` rises at frame 1; the delay and the timer end `frames` later, and again
        // `frames + 2` after that (a frame of pause, a frame of rising edge).
        for drive in [Drive::Timer, Drive::TrueDelay] {
            let fired: Vec<usize> = (0..FRAMES).filter(|&k| of(drive)[k] == 1).collect();
            assert_eq!(fired[0], 1 + frames, "{drive:?}");
            assert!(fired.windows(2).all(|pair| pair[1] - pair[0] == frames + 2));
        }
        // The hold: `y` changes every `frames` frames once it first follows `u` at frame 1.
        for drive in [Drive::TrueFalseHold, Drive::VariablePulseHold] {
            let trace = of(drive);
            let changed: Vec<usize> = (1..FRAMES).filter(|&k| trace[k] != trace[k - 1]).collect();
            assert!(
                changed.windows(2).all(|pair| pair[1] - pair[0] == frames),
                "{drive:?} {frames}: {changed:?}"
            );
        }
        // The held pulse: true for `frames` frames, false for one.
        let held = of(Drive::TrueHoldWithReset);
        let released: Vec<usize> = (0..FRAMES).filter(|&k| held[k] == 0).collect();
        assert_eq!(released[0], frames);
        assert!(
            released
                .windows(2)
                .all(|pair| pair[1] - pair[0] == frames + 1)
        );
        // The accumulating timer: `passed` first at frame `1 + frames` of each cycle, held
        // over the two frames without `u`, and still true at the rising edge after them.
        let edge = of(Drive::TimerAccumulatingEdge);
        for (k, passed) in edge.iter().enumerate() {
            let phase = k % (frames + 8);
            assert_eq!(*passed == 1, phase > frames, "frame {k}");
        }
        // The proof, in every cycle after the first (whose delays start already run, at the
        // first frame): the rising setpoint's delay has run by frame 3 when the
        // window is at most three frames and latches `yLocFal` on the measurement that just
        // fell; otherwise the debounce delay validates that measurement at frame 4 and it
        // latches there. The agreeing frame 5 clears. The falling setpoint's delay latches
        // `yLocTru` alone a window later, and the inner timer both, one frame after that.
        // They stay latched until a valid measurement agrees again.
        let proof = of(Drive::ProofDelays);
        let window = proof_window_frames(frames);
        for (k, y) in proof.iter().enumerate().skip(window + 9) {
            let phase = k % (window + 9);
            let expected = match phase {
                // The cycle before ended on a false measurement when its length is even,
                // so the true one of frame 0 is valid, and clears, a frame later.
                0 if window % 2 == 1 => 3,
                3 if window <= 3 => 1,
                4 => 1,
                p if p == 5 + window => 2,
                p if p > 5 + window => 3,
                _ => 0,
            };
            assert_eq!(*y, expected, "frame {k}, phase {phase}");
        }
        // The stage: no two changes closer than `frames` frames, and some exactly that close.
        let stage = of(Drive::Stage);
        let changed: Vec<usize> = (1..FRAMES).filter(|&k| stage[k] != stage[k - 1]).collect();
        assert!(changed.windows(2).all(|pair| pair[1] - pair[0] >= frames));
        assert!(changed.windows(2).any(|pair| pair[1] - pair[0] == frames));
    }
}

/// What the tolerance does not cover, pinned as it is (design note, section 2.2): a host that
/// adds the period at UNIX epoch time runs a clock whose rate is off by up to 1.2e-6, and over
/// 600 frames that is more than any rounding. The dwell then ends a frame late, never early.
#[test]
fn a_summed_clock_at_epoch_time_still_lands_a_long_dwell_a_frame_late() {
    let frames = 600_usize;
    let times = TENTH.instants(Clock::Summed, 1_700_000_000, 20_000);
    let fired = trace(Drive::TrueDelay, TENTH, frames as u64, &times);
    let at: Vec<usize> = (0..times.len()).filter(|&k| fired[k] == 1).collect();
    let mut armed = 1;
    let mut late = 0;
    for frame in &at {
        let waited = frame - armed;
        assert!(waited == frames || waited == frames + 1, "{waited}");
        late += usize::from(waited == frames + 1);
        armed = frame + 2;
    }
    assert_eq!((at.len(), late), (33, 33));
    // The same dwell on the nearest and the product clock at the same start is on time.
    for clock in [Clock::Nearest, Clock::Product] {
        let times = TENTH.instants(clock, 1_700_000_000, 20_000);
        let fired = trace(Drive::TrueDelay, TENTH, frames as u64, &times);
        let at: Vec<usize> = (0..times.len()).filter(|&k| fired[k] == 1).collect();
        assert_eq!(at[0], 1 + frames, "{clock:?}");
        assert!(at.windows(2).all(|pair| pair[1] - pair[0] == frames + 2));
    }
}

/// A duration authored to end just after a frame: inside the tolerance it ends at that frame,
/// outside it at the next. The cost of the rule, at its edge (design note, section 2.2).
#[test]
fn an_authored_duration_ends_at_the_frame_before_it_only_inside_the_tolerance() {
    // Whole-second frames from 0 s; the dwell is 3 s plus a little.
    let times = Grid { num: 1, den: 1 }.instants(Clock::Nearest, 0, 12);
    // The delay is armed at 1 s, so the frame at 4 s is the one a 3 s delay names; the unit
    // is that of the frame time, the larger of the two operands.
    let tolerance = 1e-9 * 3.0 + 4.0 * (4.0_f64.next_up() - 4.0);
    for (extra, at_frame) in [
        (0.0, 4),
        (0.5 * tolerance, 4),
        (0.9 * tolerance, 4),
        (1.1 * tolerance, 5),
        (1e-6, 5),
    ] {
        let dwell = 3.0 + extra;
        let table = params(&[("delayTime", Value::Real(dwell))]);
        let (block, mut region) = make("CDL.Logical.TrueDelay", &table);
        let first = times
            .iter()
            .enumerate()
            .find(|(k, t)| {
                let u = Value::Boolean(*k > 0);
                boolean(&tick(block.as_ref(), &mut region, **t, &[u])[0])
            })
            .map(|(k, _)| k);
        assert_eq!(first, Some(at_frame), "3 s + {extra:e}");
    }
}
