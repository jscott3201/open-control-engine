//! The six classes under other readings of the interval between two frames.
//!
//! Each class's response is written here from its `.mo` in the textbook form (`exp`, a sum of
//! rectangles), with the pilot's parameters, and shares nothing with the engine's kernels. The
//! input that acts over an interval is chosen by a [`Reading`]. Under [`Reading::Held`] the
//! result is the exact answer of the pilot; every other reading is a mistake the comparison has to
//! be able to see.

/// Which input acts over the interval `(t(k-1), t(k)]`, and how the state answers it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Reading {
    /// The input of frame `k-1`, answered exactly: the block-wise hold.
    Held,
    /// What the engine computed up to 0.13.0, before issues #1212 and #1213.
    Replaced,
    /// The hold one frame late: the input of frame `k-2`, answered exactly.
    OneFrameLate,
    /// The input of frame `k` itself, answered exactly over the whole interval before it.
    FrameInput,
    /// The input of frame `k-1`, but a rate limit in force at `t(k-1)` stays until `t(k)`: the
    /// switch to the decay inside the interval is missed.
    NoSwitch,
}

/// One pilot's inputs: a value per input port and frame, and the frames' instants, in seconds.
pub(super) struct Trace<'a> {
    pub(super) times: &'a [f64],
    pub(super) inputs: &'a [Vec<f64>],
}

impl Trace<'_> {
    pub(super) fn frames(&self) -> usize {
        self.times.len()
    }

    /// The length of the interval that ends at frame `k >= 1`.
    pub(super) fn step(&self, k: usize) -> f64 {
        self.times[k] - self.times[k - 1]
    }

    pub(super) fn at(&self, port: usize, k: usize) -> f64 {
        self.inputs[port][k]
    }

    pub(super) fn on(&self, port: usize, k: usize) -> bool {
        self.inputs[port][k] == 1.0
    }

    /// Whether a Boolean input is true at frame `k` and was not at the frame before; false at the
    /// first frame.
    pub(super) fn rises(&self, port: usize, k: usize) -> bool {
        k > 0 && self.on(port, k) && !self.on(port, k - 1)
    }
}

/// The frame whose input acts over the interval that ends at frame `k >= 1`.
fn source(reading: Reading, k: usize) -> usize {
    match reading {
        Reading::Held | Reading::NoSwitch => k - 1,
        Reading::OneFrameLate => k.saturating_sub(2),
        Reading::FrameInput | Reading::Replaced => k,
    }
}

/// `Reals.Derivative(y_start = 0.25)` on `k, T, u`: `der(x) = (u - x)/T`, `y = (k/T)*(u - x)`.
pub(super) fn derivative(trace: &Trace<'_>, reading: Reading) -> Vec<Vec<f64>> {
    let [gain, time_constant, u] = [0, 1, 2];
    let mut x = trace.at(u, 0) - trace.at(time_constant, 0) * 0.25 / trace.at(gain, 0);
    let mut y = Vec::new();
    for k in 0..trace.frames() {
        if k > 0 && reading != Reading::Replaced {
            let from = source(reading, k);
            let (target, t) = (trace.at(u, from), trace.at(time_constant, from));
            x = target + (x - target) * (-trace.step(k) / t).exp();
        }
        let t = trace.at(time_constant, k);
        y.push(trace.at(gain, k) / t * (trace.at(u, k) - x));
        if k > 0 && reading == Reading::Replaced {
            // One implicit step toward the frame's own input, after the output was emitted.
            let ratio = trace.step(k) / t;
            x = (x + ratio * trace.at(u, k)) / (1.0 + ratio);
        }
    }
    vec![y]
}

/// The parameters `LimitSlewRate` and `Ramp` share.
struct Limits {
    rising: f64,
    falling: f64,
    td: f64,
}

impl Limits {
    /// `der(y) = clamp((v - y)/Td, falling, rising)` over `h` seconds.
    fn step(&self, reading: Reading, y: f64, v: f64, h: f64) -> f64 {
        if reading == Reading::Replaced {
            let ratio = h / self.td;
            let implicit = (y + ratio * v) / (1.0 + ratio) - y;
            return y + implicit.clamp(self.falling * h, self.rising * h);
        }
        let distance = v - y;
        let rate = if distance > self.rising * self.td {
            self.rising
        } else if distance < self.falling * self.td {
            self.falling
        } else {
            return v - distance * (-h / self.td).exp();
        };
        let switch = (distance - rate * self.td) / rate;
        if h <= switch || reading == Reading::NoSwitch {
            y + rate * h
        } else {
            v - rate * self.td * (-(h - switch) / self.td).exp()
        }
    }
}

/// `Reals.LimitSlewRate` on `u`, from `y = u` at the start.
pub(super) fn limit_slew_rate(trace: &Trace<'_>, reading: Reading) -> Vec<Vec<f64>> {
    let limits = Limits {
        rising: 0.5,
        falling: -0.75,
        td: 0.8,
    };
    let mut y = vec![trace.at(0, 0)];
    for k in 1..trace.frames() {
        let v = trace.at(0, source(reading, k));
        y.push(limits.step(reading, y[k - 1], v, trace.step(k)));
    }
    vec![y]
}

/// `Reals.Ramp` on `u, active`: the limiter while `active`, restarted from `u` where it rises.
pub(super) fn ramp(trace: &Trace<'_>, reading: Reading) -> Vec<Vec<f64>> {
    let [u, active] = [0, 1];
    let limits = Limits {
        rising: 0.6,
        falling: -0.8,
        td: 0.5,
    };
    let mut internal = trace.at(u, 0);
    let mut y = Vec::new();
    for k in 0..trace.frames() {
        if trace.rises(active, k) {
            internal = trace.at(u, k);
        } else if k > 0 {
            let from = source(reading, k);
            if trace.on(active, from) {
                internal = limits.step(reading, internal, trace.at(u, from), trace.step(k));
            }
        }
        y.push(if trace.on(active, k) {
            internal
        } else {
            trace.at(u, k)
        });
    }
    vec![y]
}

/// `Reals.MovingAverage(delta)` on `u`, for the windows of 3 s and 2.5 s. The formula it had
/// before counted the frame's own input over the interval before it, which is
/// [`Reading::FrameInput`].
pub(super) fn moving_average(trace: &Trace<'_>, reading: Reading) -> Vec<Vec<f64>> {
    let start = trace.times[0];
    // The integral of the held input from the start to `t`, one rectangle per interval.
    let integral = |t: f64| -> f64 {
        (1..trace.frames())
            .map(|k| {
                let width = (t.min(trace.times[k]) - trace.times[k - 1]).max(0.0);
                trace.at(0, source(reading, k)) * width
            })
            .sum()
    };
    [3.0, 2.5]
        .map(|delta| {
            trace
                .times
                .iter()
                .map(|&t| {
                    let window = integral(t) - integral((t - delta).max(start));
                    let full = t - start >= delta;
                    window / if full { delta } else { t - start + 1e-3 }
                })
                .collect()
        })
        .to_vec()
}

/// `Logical.TimerAccumulating(t)` on `u, reset`, for the thresholds 2.5 s and 1.5 s: `y` and
/// `passed` of each, a Boolean as 1 or 0. No threshold here is reached at a frame.
pub(super) fn timer_accumulating(trace: &Trace<'_>, reading: Reading) -> Vec<Vec<f64>> {
    let [u, reset] = [0, 1];
    let mut columns = Vec::new();
    for threshold in [2.5, 1.5] {
        let (mut accumulated, mut passed) = (0.0, false);
        let (mut y, mut flags) = (Vec::new(), Vec::new());
        for k in 0..trace.frames() {
            if k > 0 {
                let both_ends = trace.on(u, k) && trace.on(u, k - 1);
                let counts = match reading {
                    Reading::Replaced => both_ends,
                    _ => trace.on(u, source(reading, k)),
                };
                if counts {
                    accumulated += trace.step(k);
                }
            }
            if trace.rises(reset, k) {
                (accumulated, passed) = (0.0, false);
            } else if trace.rises(u, k) {
                passed = accumulated >= threshold;
            } else {
                let falls = k > 0 && !trace.on(u, k) && trace.on(u, k - 1);
                let looks = trace.on(u, k) || (falls && reading != Reading::Replaced);
                passed |= looks && accumulated >= threshold;
            }
            y.push(accumulated);
            flags.push(f64::from(u8::from(passed)));
        }
        columns.extend([y, flags]);
    }
    columns
}

/// `Reals.IntegratorWithReset(k = 1, y_start = 0)` on `u, y_reset_in, trigger`.
pub(super) fn integrator_with_reset(trace: &Trace<'_>, reading: Reading) -> Vec<Vec<f64>> {
    let [u, reset_in, trigger] = [0, 1, 2];
    let mut state = 0.0;
    let mut y = Vec::new();
    for k in 0..trace.frames() {
        if k > 0 && reading != Reading::Replaced {
            state += trace.at(u, source(reading, k)) * trace.step(k);
        }
        let resets = trace.rises(trigger, k);
        if resets {
            state = trace.at(reset_in, k);
        }
        y.push(state);
        if k > 0 && reading == Reading::Replaced && !resets {
            // The frame's own input over the interval before it, after the output was emitted.
            state += trace.at(u, k) * trace.step(k);
        }
    }
    vec![y]
}
