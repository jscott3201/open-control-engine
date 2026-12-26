//! Closed-form continuous-time CDL PI.
//!
//! Shared by `g36_freeze_protection_heating_coil_continuous_time.rs`, which checks it against a
//! stepped integration of the equations, and by `oce-api`'s facade tests of the G36 loops. It
//! depends on nothing but `std`.

/// Closed-form continuous-time CDL PI (no derivative, `r = 1`, reverse acting).
#[derive(Clone, Copy)]
pub struct ContinuousPi {
    pub k: f64,
    pub ti: f64,
    pub ni: f64,
    pub y_min: f64,
    pub y_max: f64,
}

impl ContinuousPi {
    pub fn output(&self, x: f64, e: f64) -> f64 {
        (self.k * e + x).clamp(self.y_min, self.y_max)
    }

    /// Operating mode at state `x` and error `e`. On a limit, the error's sign decides whether
    /// the loop is entering saturation or moving off it.
    pub fn mode(&self, x: f64, e: f64) -> Mode {
        let unlimited = self.k * e + x;
        if unlimited > self.y_max || (unlimited == self.y_max && e > 0.0) {
            Mode::Saturated(self.y_max)
        } else if unlimited < self.y_min || (unlimited == self.y_min && e < 0.0) {
            Mode::Saturated(self.y_min)
        } else {
            Mode::Unsaturated
        }
    }

    /// Exact integrator state after `duration` seconds of constant error `e`, starting from `x`.
    ///
    /// The mode is classified once from the starting state and then carried across each switch,
    /// so a switching state that rounds back past a limit cannot re-enter the mode it just left.
    pub fn advance(&self, mut x: f64, e: f64, duration: f64) -> f64 {
        let tau = self.ti * self.ni;
        let mut remaining = duration;
        let mut mode = self.mode(x, e);
        // Each pass ends in a mode switch; a constant error crosses at most three modes.
        for _ in 0..4 {
            if remaining <= 0.0 {
                return x;
            }
            match mode {
                Mode::Saturated(limit) => {
                    // der(x) = -(x - target)/tau; the loop leaves this limit when x reaches
                    // `boundary`, which happens only if the target lies beyond it.
                    let target = limit + self.k * e * (self.ni - 1.0);
                    let boundary = limit - self.k * e;
                    let leaves = (x - boundary) * (target - boundary) < 0.0;
                    if leaves {
                        let exit = tau * ((x - target) / (boundary - target)).ln();
                        if exit < remaining {
                            x = boundary;
                            remaining -= exit;
                            mode = Mode::Unsaturated;
                            continue;
                        }
                    }
                    return target + (x - target) * (-remaining / tau).exp();
                }
                Mode::Unsaturated => {
                    let slope = (self.k / self.ti) * e;
                    if slope == 0.0 {
                        return x;
                    }
                    let limit = if slope > 0.0 { self.y_max } else { self.y_min };
                    let reach = ((limit - self.k * e - x) / slope).max(0.0);
                    if reach >= remaining {
                        return x + slope * remaining;
                    }
                    x = limit - self.k * e;
                    remaining -= reach;
                    mode = Mode::Saturated(limit);
                }
            }
        }
        panic!("constant-error PI response switched modes more than three times");
    }
}

/// PI operating mode under a constant error.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Unsaturated,
    /// Output held at this limit; the anti-windup term is active.
    Saturated(f64),
}

/// Continuous-time PI outputs at each frame instant, from `xI = 0`, with each frame's error held
/// until the next frame.
pub fn closed_form(pi: &ContinuousPi, time: &[f64], errors: &[f64]) -> Vec<f64> {
    assert_eq!(time.len(), errors.len());
    let mut x = 0.0;
    let mut output = Vec::with_capacity(time.len());
    for (row, &e) in errors.iter().enumerate() {
        output.push(pi.output(x, e));
        if let Some(next) = time.get(row + 1) {
            x = pi.advance(x, e, next - time[row]);
        }
    }
    output
}
