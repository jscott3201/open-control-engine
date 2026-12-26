//! The limited PID under the step the engine takes and under the mistakes a step can make.
//!
//! The response of `PID.mo` to an error held over an interval is written here in the textbook
//! form: a ramp and an exponential between the limits, two exponentials at a limit, and each switch
//! between the two found by scanning the interval. It shares nothing with the engine's kernel or
//! with `tools/pid-held-input-step/`. Under [`Version::Held`] it is the exact answer of the pilot.
//! Every other version is a mistake that the comparison has to be able to see.
//!
//! The exponential is `libm`'s, which gives the same bits on every platform: the table of the mistakes
//! is compared as text.

use super::super::readings::Trace;
use libm::exp;

/// How a controller moves its states over the interval `(t(k-1), t(k)]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Version {
    /// The exact response to the error of frame `k-1`.
    Held,
    /// What the engine computed up to 0.13.0, before issue #1214: after the output of frame `k`, one
    /// explicit step of the integrator and one implicit step of the filter from that frame's error.
    Replaced,
    /// The exact response to the error of frame `k-2`.
    OneFrameLate,
    /// The exact response to the error of frame `k` itself.
    FrameInput,
    /// The first switch inside an interval is missed: the output stays at its limit, or between the
    /// limits, until the frame.
    FirstSwitchMissed,
    /// The last switch inside an interval is missed.
    LastSwitchMissed,
    /// The integrator never sees the anti-windup term.
    NoAntiWindup,
    /// The derivative term is 0 throughout, so no change of the error kicks the output.
    NoKick,
    /// A `trigger` that is true at the first frame resets the integrator there.
    ResetAtStart,
    /// A reset takes `P + D` from the error of frame `k-1`, not from the frame's own.
    ResetFromOldError,
}

/// One controller of a pilot.
pub(super) struct Law {
    pub(super) k: f64,
    pub(super) ti: f64,
    /// `Td`, for a controller with a derivative term.
    pub(super) td: Option<f64>,
    pub(super) ni: f64,
    pub(super) nd: f64,
    pub(super) r: f64,
    /// `yMin` and `yMax`.
    pub(super) limits: [f64; 2],
    /// 1 or, with `reverseActing = false`, -1.
    pub(super) direction: f64,
    pub(super) xi_start: f64,
    pub(super) yd_start: f64,
    /// Where a rise of `trigger` puts the output; `PID` has no trigger.
    pub(super) y_reset: Option<f64>,
}

/// The states of a controller, and how often its output switched on the way there.
#[derive(Clone, Copy)]
struct States {
    x_i: f64,
    x_d: f64,
    switches: usize,
}

/// The first instant in `(0, h]` at which `reached` holds: the bracket is found on a geometric
/// grid, and halved until no double is left inside.
fn first(h: f64, reached: impl Fn(f64) -> bool) -> Option<f64> {
    let (mut before, mut at) = (0.0, h * 1e-9);
    while !reached(at) {
        if at == h {
            return None;
        }
        (before, at) = (at, (at * 1.02).min(h));
    }
    loop {
        let middle = f64::midpoint(before, at);
        if middle <= before || middle >= at {
            return Some(at);
        }
        if reached(middle) {
            at = middle;
        } else {
            before = middle;
        }
    }
}

impl Law {
    /// `D` for the error `e` and the filter state `x_d`.
    fn derivative_term(&self, e: f64, x_d: f64) -> f64 {
        self.td.map_or(0.0, |_| self.k * self.nd * (e - x_d))
    }

    /// The exact response to `e` over `h` seconds. The switch number `missed`, counted from 0, is
    /// not taken, and the output keeps its regime from there to the end.
    fn respond(&self, e: f64, from: States, h: f64, missed: Option<usize>) -> States {
        let (p, rate, windup) = (self.k * e, self.k * e / self.ti, self.ti * self.ni);
        let tau = self.td.map_or(1.0, |td| td / self.nd);
        let decay = |t: f64| exp(-t / tau);
        let mut d = self.derivative_term(e, from.x_d);
        let mut x_i = from.x_i;
        let mut limit = self
            .limits
            .into_iter()
            .zip([-1.0, 1.0])
            .find(|(limit, side)| (p + d + x_i - limit) * side > 0.0);
        let (mut left, mut switches) = (h, 0);
        loop {
            let w = p + d + x_i;
            // The unlimited output `t` seconds on, between the limits and at one of them.
            let between = |t: f64| w + rate * t - d * (1.0 - decay(t));
            let limited = |limit: f64, t: f64| {
                let slow = exp(-t / windup);
                let shared = d * windup / (tau - windup);
                let steady = rate * windup;
                limit + steady + (w - limit - steady + shared) * slow - shared * decay(t)
            };
            let switch = first(left, |t| match limit {
                Some((limit, side)) => (limited(limit, t) - limit) * side < 0.0,
                None => between(t) < self.limits[0] || between(t) > self.limits[1],
            })
            .filter(|_| missed != Some(switches));
            let t = switch.unwrap_or(left);
            let later = limit.map_or_else(|| between(t), |(limit, _)| limited(limit, t));
            d *= decay(t);
            x_i = later - p - d;
            left -= t;
            if switch.is_none() {
                let x_d = e - d / (self.k * self.nd);
                return States { x_i, x_d, switches };
            }
            switches += 1;
            limit = match limit {
                Some(_) => None,
                None if later > self.limits[1] => Some((self.limits[1], 1.0)),
                None => Some((self.limits[0], -1.0)),
            };
        }
    }

    fn interval(&self, version: Version, e: f64, from: States, h: f64) -> States {
        match version {
            Version::FirstSwitchMissed => self.respond(e, from, h, Some(0)),
            Version::LastSwitchMissed => {
                let switches = self.respond(e, from, h, None).switches;
                self.respond(e, from, h, switches.checked_sub(1))
            }
            Version::NoAntiWindup => States {
                x_i: from.x_i + self.k * e / self.ti * h,
                ..self.respond(e, from, h, None)
            },
            Version::NoKick => self.respond(e, States { x_d: e, ..from }, h, None),
            _ => self.respond(e, from, h, None),
        }
    }

    /// `y` and `x_i` at every frame of `trace`, whose inputs are `u_s`, `u_m` and `trigger`.
    pub(super) fn show(&self, trace: &Trace<'_>, version: Version) -> [Vec<f64>; 2] {
        let [set_point, measurement, trigger] = [0, 1, 2];
        let error = |k: usize| {
            self.direction * (trace.at(set_point, k) - trace.at(measurement, k)) / self.r
        };
        let mut states = States {
            x_i: self.xi_start,
            x_d: error(0) - self.yd_start / (self.k * self.nd),
            switches: 0,
        };
        let (mut y, mut x_i) = (Vec::new(), Vec::new());
        for k in 0..trace.frames() {
            if k > 0 && version != Version::Replaced {
                let from = match version {
                    Version::OneFrameLate => k.saturating_sub(2),
                    Version::FrameInput => k,
                    _ => k - 1,
                };
                states = self.interval(version, error(from), states, trace.step(k));
            }
            let e = error(k);
            if version == Version::NoKick {
                states.x_d = e;
            }
            let shown = self.k * e + self.derivative_term(e, states.x_d);
            let at_start = version == Version::ResetAtStart && k == 0 && trace.on(trigger, 0);
            let reset = self.y_reset.filter(|_| at_start || trace.rises(trigger, k));
            if let Some(y_reset) = reset {
                let e = if version == Version::ResetFromOldError {
                    error(k - 1)
                } else {
                    e
                };
                states.x_i = y_reset - self.k * e - self.derivative_term(e, states.x_d);
            }
            let w = shown + states.x_i;
            let limited = w.clamp(self.limits[0], self.limits[1]);
            y.push(limited);
            x_i.push(states.x_i);
            if k > 0 && version == Version::Replaced {
                let windup = (w - limited) / (self.k * self.ni);
                if reset.is_none() {
                    states.x_i += self.k / self.ti * (e - windup) * trace.step(k);
                }
                if let Some(td) = self.td {
                    let ratio = trace.step(k) / (td / self.nd);
                    states.x_d = (states.x_d + ratio * e) / (1.0 + ratio);
                }
            }
        }
        [y, x_i]
    }
}
