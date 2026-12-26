//! The exact step of the limited PID controllers under a held error.
//!
//! [`pid_step`] moves the integrator and derivative-filter states of `CDL.Reals.PID` and
//! `CDL.Reals.PIDWithReset` across one interval in which the error is constant. It is a
//! **transcription** of the listing in section 3 of `docs/design/pid-held-input-step.md`, step for
//! step, and that listing governs: where this file and the note differ, this file has a defect.
//! Each `// L5`-style comment names the step of the listing that the lines below it transcribe.
//! Do not simplify, regroup or reorder an expression here: the order of the factors in a product,
//! the parentheses of a sum and the direction of a comparison are all part of the listing.
//!
//! The equations, with `e` held, `P = k e`, `D = k Nd (e - x_D)` and `w = P + D + x_I`:
//!
//! - the filter state obeys `der(x_D) = (e - x_D) Nd / Td`;
//! - between the limits `der(x_I) = k e / Ti`;
//! - at a limit `L` the anti-windup term acts: `der(x_I) = k e / Ti - (w - L) / (Ti Ni)`.
//!
//! The step joins the closed solutions of these at the instants where the output leaves or enters a
//! limit. There are at most four such switches: at most two phases ([`Integrator::phase`]), each
//! with at most one leave ([`Integrator::leave`]) and one entry ([`Integrator::cross`]).
//!
//! **Names.** The listing's symbols are spelled in ASCII: `x`, `d`, `lo`, `hi`, `rem` as there;
//! `y_p` is `P`; `kappa`, `rho`, `dq` are `κ`, `ρ`, `dq`; `se`, `ae`, `sd` are the sign and size of
//! `e` and the sign of `D₀`; `eps0`, `u0` are `ε₀`, `u₀`; `ln_c` is `lnc`. `reg` (the regime) and
//! the directions are doubles, `+1`, `-1` or `0`, so that a product with one is an exact
//! multiplication (I14 and the note below it).
//!
//! **What the kernel is.** `no_std`, allocation-free, and panic-free for every `f64` operand. Its
//! only loops are the bisection of [`locate`], at most 63 halvings, and the fixed factor lists of
//! [`xprod`]. A step makes at most 980 calls of `exp`, `expm1` and `log` and 674 of [`xprod`]
//! (section 7 of the note). It reads no connector and raises no fault.
//!
//! **A NaN is a result, not an error** (section 5 of the note). The step returns the canonical
//! quiet NaN where the listing says so. A NaN that comes out of arithmetic keeps the payload the
//! target gives it, so the caller stores each state through `canonicalize_real`, as it does for the
//! other held-input kernels.
//!
//! The classes call it from their advance. Their output is formed with [`proportional_term`] and
//! [`derivative_term`], which are the products of I2: one form of each term in both places (decision
//! R5 of the note).

use oce_model::determinism::CANONICAL_NAN_BITS;

use crate::math::{frexp, scalbn};

// The three inexact functions. The crate's tests count the calls on their way to the same
// functions, so the counted kernel is this one.
#[cfg(not(test))]
use crate::math::{exp, expm1, log};
#[cfg(test)]
use trace::{exp, expm1, log};

#[cfg(test)]
mod trace;

#[cfg(test)]
mod bits_tests;
#[cfg(test)]
mod cost_tests;
#[cfg(test)]
mod domain_tests;
#[cfg(test)]
mod fine_step_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod identity_tests;
#[cfg(test)]
mod integer_products;
#[cfg(test)]
mod named_case_tests;
#[cfg(test)]
mod product_tests;
#[cfg(test)]
mod switch_tests;
#[cfg(test)]
mod threshold_tests;

/// Statements that exist only in the crate's test build: what `trace` counts and records of a
/// step. None of them is part of the listing, and none reaches the engine.
#[cfg(test)]
macro_rules! in_tests {
    ($($statement:tt)*) => {{ $($statement)* }};
}
#[cfg(not(test))]
macro_rules! in_tests {
    ($($statement:tt)*) => {};
}

/// C5: `ln 2`, bits `3FE62E42FEFA39EF`.
const LN2: f64 = core::f64::consts::LN_2;
/// C5: `2^900`. A state, limit or term above this magnitude takes the prescale of I4.
const BIG: f64 = power_of_two(900);
/// C5: `2^-250`, the prescale.
const DOWN: f64 = power_of_two(-250);
/// C5: `2^250`, which undoes [`DOWN`].
const UP: f64 = power_of_two(250);
/// C5: the step number beyond which a decaying factor is `+0` by rule: `exp(-746)` is zero.
const CUT: f64 = 746.0;
/// The NaN the listing returns (S1, I1, I3, I13).
const CANONICAL_NAN: f64 = f64::from_bits(CANONICAL_NAN_BITS);

/// `2^exponent`, for the exponent of a normal double.
const fn power_of_two(exponent: i64) -> f64 {
    f64::from_bits(((exponent + 1023) as u64) << 52)
}

/// C8: the parameters of a step. Every value is finite, `k`, `ti`, `td`, `ni` and `nd` are at least
/// `1e-13` and `y_min <= y_max`; the load refuses anything else. Outside that domain the step still
/// returns, without a panic, and the result has no meaning.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PidStepParameters {
    /// Whether the class has the integral part (`PI`, `PID`).
    pub(crate) with_i: bool,
    /// Whether the class has the derivative part (`PD`, `PID`).
    pub(crate) with_d: bool,
    /// Proportional gain.
    pub(crate) k: f64,
    /// Integral time constant, in seconds.
    pub(crate) ti: f64,
    /// Derivative time constant, in seconds.
    pub(crate) td: f64,
    /// Anti-windup constant: the output's excess decays with the time constant `ti * ni`.
    pub(crate) ni: f64,
    /// Derivative-filter constant: the filter's time constant is `td / nd`.
    pub(crate) nd: f64,
    /// Lower limit of the output.
    pub(crate) y_min: f64,
    /// Upper limit of the output.
    pub(crate) y_max: f64,
}

/// The two states a step moves. A class without a part has no such state: the step returns that
/// field as it was given.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PidStates {
    /// The integrator state `x_I`, in the unit of the output.
    pub(crate) x_i: f64,
    /// The state `x_D` of the derivative filter, in the unit of the error.
    pub(crate) x_d: f64,
}

/// One exact step of the limited PID controller with the error `e` held over `h` seconds.
///
/// - `h = 0` returns the states as they were given, whatever they are. A NaN, negative or infinite
///   `h` returns a NaN for each state the class has.
/// - A NaN or infinite `e`, `x_i` or (with a derivative part) `x_d` gives a NaN integrator state.
///   A NaN or infinite `e` or `x_d` gives the filter state `e + x_d`; the filter does not read
///   `x_i`, so a bad `x_i` alone leaves its state the ordinary response.
/// - **Rule R:** where `k e` or `k nd (e - x_d)` is not representable, the integrator state is a
///   NaN. The filter state is not affected.
/// - Where the exact integrator state is beyond the double range, the result is the infinity of its
///   sign.
/// - Otherwise the integrator state is within `1e-11` of the exact one relative to the size of the
///   block's own terms for the step (section 6 of the note), and the filter state within `1e-13` of
///   the larger of `e` and the filter states. Both bounds are measured, not proved: the largest
///   integrator error over the tests' fixture is `4.1e-16`, and over 110,000 cases of the
///   reference's `fuzz.py`, which include terms near the end of the double range, `2.9e-14`.
///
/// Never panics.
#[must_use]
pub(crate) fn pid_step(
    parameters: &PidStepParameters,
    e: f64,
    states: PidStates,
    h: f64,
) -> PidStates {
    let PidStepParameters { with_i, with_d, .. } = *parameters;
    let PidStates { x_i, x_d } = states;
    // S1
    if !(0.0..f64::INFINITY).contains(&h) {
        return PidStates {
            x_i: if with_i { CANONICAL_NAN } else { x_i },
            x_d: if with_d { CANONICAL_NAN } else { x_d },
        };
    }
    // S2
    if h == 0.0 {
        return states;
    }
    // S3 to S5: the integrator takes the filter state given to the step, not the new one.
    PidStates {
        x_d: if with_d {
            filter_state(parameters, e, x_d, h)
        } else {
            x_d
        },
        x_i: if with_i {
            integrator_state(parameters, e, x_i, x_d, h)
        } else {
            x_i
        },
    }
}

/// The proportional term `P = k e` of the output, formed as I2 forms it for the step.
///
/// `k` is finite and positive. The result is infinite only where the product rounds to it, and a NaN
/// or infinite `e` passes through.
#[must_use]
pub(crate) fn proportional_term(k: f64, e: f64) -> f64 {
    q(&[k, e], &[])
}

/// The derivative term `D = k Nd (e - x_D)` of the output, formed as I2 forms it for the step: a
/// difference of finite operands that overflows is taken in halves.
///
/// `k` and `nd` are finite and positive. The result is infinite only where the exact term rounds to
/// it, and a NaN or infinite `e` or `x_d` gives the difference's own NaN or infinity. That case
/// returns before the product: H2 decides by the exponent, which a NaN does not have, so
/// `2 k nd >= 2^1024` would show a NaN as an infinity. I1 keeps such operands from the step.
#[must_use]
pub(crate) fn derivative_term(k: f64, nd: f64, e: f64, x_d: f64) -> f64 {
    let difference = e - x_d;
    if difference.is_finite() {
        return q(&[k, nd, difference], &[]);
    }
    let half = 0.5 * e - 0.5 * x_d;
    if half.is_finite() {
        q(&[2.0, k, nd, half], &[])
    } else {
        half
    }
}

/// F: the derivative filter's state after the step.
fn filter_state(parameters: &PidStepParameters, e: f64, x_d: f64, h: f64) -> f64 {
    // F1
    if !(e.is_finite() && x_d.is_finite()) {
        return e + x_d;
    }
    // F2
    let b_h = q(&[h, parameters.nd], &[parameters.td]);
    let g = -expm1(-b_h);
    // F3
    if g == 1.0 {
        return e;
    }
    // F4
    let d = e - x_d;
    if !d.is_finite() {
        return x_d * exp(-b_h) + e * g;
    }
    // F5
    x_d + d * g
}

/// I: the integrator state after the step.
fn integrator_state(parameters: &PidStepParameters, e: f64, x_i: f64, x_d: f64, h: f64) -> f64 {
    let PidStepParameters {
        with_d,
        k,
        ti,
        td,
        ni,
        nd,
        y_min,
        y_max,
        ..
    } = *parameters;
    // I1
    if !(e.is_finite() && x_i.is_finite() && (x_d.is_finite() || !with_d)) {
        return CANONICAL_NAN;
    }
    // I2
    let (mut kappa, mut x, mut lo, mut hi) = (1.0, x_i, y_min, y_max);
    let (mut dx, mut f) = (0.0, 1.0);
    if with_d {
        dx = e - x_d;
        if !dx.is_finite() {
            dx = 0.5 * e - 0.5 * x_d;
            f = 2.0;
        }
    }
    let mut y_p = q(&[kappa, k, e], &[]);
    let mut d0 = q(&[kappa, f, k, nd, dx], &[]);
    // I3
    if !(y_p.is_finite() && d0.is_finite()) {
        return CANONICAL_NAN;
    }
    // I4
    let largest = x_i
        .abs()
        .max(y_min.abs())
        .max(y_max.abs())
        .max(y_p.abs())
        .max(d0.abs());
    let scaled = largest > BIG;
    if scaled {
        in_tests!(trace::prescaled(););
        kappa = DOWN;
        x = x_i * DOWN;
        lo = y_min * DOWN;
        hi = y_max * DOWN;
        y_p = q(&[kappa, k, e], &[]);
        d0 = q(&[kappa, f, k, nd, dx], &[]);
    }
    // I5
    let se = sign3(e);
    let ae = e.abs();
    let dterm = with_d && d0 != 0.0;
    let c = q(&[kappa, k, ni, e], &[]);
    let ln_c = if se != 0.0 {
        lnq(&[kappa, k, ni, ae], &[])
    } else {
        0.0
    };
    // I6
    let (mut rho, mut dq) = (0.0, 1.0);
    if dterm {
        rho = q(&[ti, ni, nd], &[td]);
        dq = if rho <= 1.0 {
            1.0 - rho
        } else {
            1.0 - 1.0 / rho
        };
    }
    // I7
    let mut step = Integrator {
        k,
        ti,
        td,
        ni,
        nd,
        e,
        kappa,
        lo,
        hi,
        lo_less_p: lo - y_p,
        hi_less_p: hi - y_p,
        y_p,
        se,
        ae,
        dterm,
        c,
        ln_c,
        rho,
        dq,
        x,
        d: if dterm { d0 } else { 0.0 },
        poison: false,
    };
    if lo == hi {
        // I8
        step.x += step.gain(h, step.excess(1.0));
    } else {
        // I9
        let w = (step.y_p + step.d) + step.x;
        let mut reg = if w > hi {
            1.0
        } else if w < lo {
            -1.0
        } else {
            0.0
        };
        // I10
        let sd = sign3(d0);
        let (mut first, mut t_sigma, mut two) = (se, 0.0, false);
        if dterm && se == 0.0 {
            first = -sd;
        } else if dterm && se == sd {
            // I11
            let Product { m, exponent, .. } = xprod(&[d0.abs(), ti, nd], &[kappa, k, ae, td]);
            if exponent > 1 || (exponent == 1 && m > 0.5) {
                let b_sigma = f64::from(exponent) * LN2 + log(m);
                if b_sigma > 0.0 {
                    t_sigma = q(&[b_sigma, td], &[nd]);
                    in_tests!(trace::compared(trace::Threshold::SecondPhase, t_sigma, h););
                    if t_sigma > 0.0 {
                        first = -se;
                        two = t_sigma < h;
                    }
                }
            }
        }
        // I12. The end regime has a reader in the tests alone: the next step classifies afresh (I9).
        let _end_regime = if two {
            reg = step.phase(first, t_sigma, reg);
            step.phase(se, h - t_sigma, reg)
        } else {
            step.phase(first, h, reg)
        };
        in_tests!(trace::ended(_end_regime););
    }
    // I13
    if step.poison {
        return CANONICAL_NAN;
    }
    // I14
    if scaled { step.x * UP } else { step.x }
}

/// The running state of one integrator step (`x`, `d`, `poison`) beside what I2 to I7 fixed for it.
struct Integrator {
    k: f64,
    ti: f64,
    td: f64,
    ni: f64,
    nd: f64,
    /// The held error.
    e: f64,
    /// The scale of the step: 1, or [`DOWN`] after the prescale of I4.
    kappa: f64,
    /// `L(-1)`, scaled.
    lo: f64,
    /// `L(+1)`, scaled.
    hi: f64,
    /// `LP(-1) = lo - P`.
    lo_less_p: f64,
    /// `LP(+1) = hi - P`.
    hi_less_p: f64,
    /// `P`, the proportional term, scaled.
    y_p: f64,
    /// The sign of the error: `+1`, `-1` or `0`.
    se: f64,
    /// The magnitude of the error.
    ae: f64,
    /// Whether the step has a derivative term at all (I5).
    dterm: bool,
    /// `c = k Ni e`, scaled: the excess the output settles to at a limit. It may be infinite.
    c: f64,
    /// The logarithm of the magnitude of `c`, where `e` is not zero.
    ln_c: f64,
    /// `ρ = Ti Ni Nd / Td`: the ratio of the two time constants. Zero without a derivative term.
    rho: f64,
    /// I6: `1 - ρ` or `1 - 1/ρ`, formed once, so no use of it can disagree with another.
    dq: f64,
    /// The integrator state, scaled.
    x: f64,
    /// The derivative term, scaled.
    d: f64,
    /// Whether a decision met a NaN (L6, K4).
    poison: bool,
}

/// What V1 to V6 fix for a piece that starts at a limit with the output heading inward.
struct LeavePiece {
    /// The limit's side: `+1` or `-1`.
    m: f64,
    /// `m ε₀`, the size of the excess at the start.
    u0: f64,
    /// Whether the piece has a derivative term.
    dd: bool,
    /// Whether the extremum of the excess decides the leave (M1 of the note).
    ext: bool,
    /// `ρ D`, for `ρ <= 1`.
    rho_d: f64,
    /// `Θ` of V5, for `ext` and `ρ > 1`.
    theta: f64,
    /// `W` of V6, for `ext` and `ρ <= 1`.
    w: f64,
    /// `ln W`, where `W > 0`.
    ln_w: f64,
    /// `λ` of V6, where `W > 0`.
    lambda: f64,
}

impl Integrator {
    /// `L(m)`.
    fn limit(&self, m: f64) -> f64 {
        if m > 0.0 { self.hi } else { self.lo }
    }

    /// `LP(m) = L(m) - P`.
    fn limit_less_p(&self, m: f64) -> f64 {
        if m > 0.0 {
            self.hi_less_p
        } else {
            self.lo_less_p
        }
    }

    /// A1: `s` in time constants of the anti-windup decay.
    fn a(&self, s: f64) -> f64 {
        q(&[s], &[self.ti, self.ni])
    }

    /// A2: `s` in time constants of the derivative filter.
    fn b(&self, s: f64) -> f64 {
        q(&[s, self.nd], &[self.td])
    }

    /// A3: the integral over `s` seconds between the limits.
    fn ramp(&self, s: f64) -> f64 {
        if self.se == 0.0 {
            0.0
        } else {
            q(&[self.kappa, self.k, self.e, s], &[self.ti])
        }
    }

    /// A4: how far the unlimited output is beyond the limit on side `m`.
    fn excess(&self, m: f64) -> f64 {
        ((self.y_p + self.d) + self.x) - self.limit(m)
    }

    /// A5: the derivative term after `s` seconds without a switch.
    fn decay(&mut self, s: f64) {
        if self.d != 0.0 {
            self.d *= exp(-self.b(s));
        }
    }

    /// G: the change of the integrator state over `s` seconds at a limit, from the excess `eps0`.
    fn gain(&self, s: f64, eps0: f64) -> f64 {
        let d = self.d;
        // G1
        let a = self.a(s);
        let ga = -expm1(-a);
        in_tests!(trace::compared(trace::Threshold::UnitStepInGain, a, 1.0););
        // G2
        let cg = if self.se == 0.0 {
            0.0
        } else if a >= 1.0 {
            self.c * ga
        } else if a == 0.0 {
            self.ramp(s)
        } else {
            self.ramp(s) * (ga / a)
        };
        // G3
        let base = cg - (eps0 - d) * ga;
        // G4
        if d == 0.0 {
            return base;
        }
        // G5
        let b = self.b(s);
        let dk = if self.rho <= 1.0 {
            if b > CUT {
                0.0
            } else {
                let z = if self.dq == 0.0 { 0.0 } else { a * self.dq };
                d * (exp(-b) * shape(a, z, self.dq))
            }
        // G6
        } else if a > CUT {
            0.0
        } else {
            q(&[d, self.td], &[self.ti, self.ni, self.nd])
                * (exp(-a) * shape(b, b * self.dq, self.dq))
        };
        // G7
        base - dk
    }

    /// V: a piece of at most `rem` seconds that starts at limit `m` with the output heading inward.
    /// Returns its length, whether the output left the limit at its end, and the excess at its start.
    fn leave(&mut self, m: f64, rem: f64) -> (f64, bool, f64) {
        let d = self.d;
        // V1
        let eps0 = self.excess(m);
        let u0 = m * eps0;
        in_tests!(trace::compared(trace::Threshold::NoExcess, u0, 0.0););
        // V2
        if u0 <= 0.0 {
            return (0.0, true, eps0);
        }
        // V3
        let dd = d != 0.0;
        let ext = dd && self.se == m && m * d > 0.0;
        let ad = d.abs();
        // V4
        let rho_d = if dd && self.rho <= 1.0 {
            q(&[d, self.ti, self.ni, self.nd], &[self.td])
        } else {
            0.0
        };
        // V5
        let theta = if ext && self.rho > 1.0 {
            (1.0 - q(
                &[self.kappa, self.k, self.ae, self.td],
                &[ad, self.ti, self.nd],
            )) + q(&[u0, self.td], &[ad, self.ti, self.ni, self.nd])
        } else {
            0.0
        };
        // V6
        let (mut w, mut ln_w, mut lambda) = (0.0, 0.0, 0.0);
        if ext && self.rho <= 1.0 {
            w = u0 + (rho_d.abs() - self.c.abs());
            if w > 0.0 {
                ln_w = log(w);
                lambda = lnq(
                    &[ad, self.ti, self.ni, self.nd, self.ti, self.ni, self.nd],
                    &[self.td, self.td],
                );
            }
        }
        let piece = LeavePiece {
            m,
            u0,
            dd,
            ext,
            rho_d,
            theta,
            w,
            ln_w,
            lambda,
        };
        // V7
        if self.left(&piece, rem) {
            return (locate(|s| self.left(&piece, s), rem), true, eps0);
        }
        // V8
        (rem, false, eps0)
    }

    /// L: whether the output has left the limit of `piece` by `s` seconds.
    fn left(&mut self, piece: &LeavePiece, s: f64) -> bool {
        in_tests!(trace::predicate(););
        let &LeavePiece { m, u0, dd, ext, .. } = piece;
        // L1
        let a = self.a(s);
        let b = if dd { self.b(s) } else { 0.0 };
        let slow = if dd && self.rho <= 1.0 { b } else { a };
        // L2
        let cm = if self.se == 0.0 {
            0.0
        } else {
            in_tests!(trace::compared(trace::Threshold::UnitStepInLeave, a, 1.0););
            let ga = -expm1(-a);
            let ln_cg = if a >= 1.0 {
                self.ln_c + log(ga)
            } else if a == 0.0 {
                lnq(&[self.kappa, self.k, self.ae, s], &[self.ti])
            } else {
                lnq(&[self.kappa, self.k, self.ae, s], &[self.ti]) + log(ga / a)
            };
            (m * self.se) * exp(slow + ln_cg)
        };
        let u = if !dd {
            // L3
            u0 + cm
        } else if self.rho > 1.0 {
            // L4
            let y = shape(b, b * self.dq, self.dq);
            if ext && y > piece.theta {
                return true;
            }
            if cm.abs() == f64::INFINITY {
                cm
            } else {
                (u0 + cm) - (m * self.d) * y
            }
        } else {
            // L5
            let z = if self.dq == 0.0 { 0.0 } else { a * self.dq };
            let x = shape(a, z, self.dq);
            if ext && piece.w <= 0.0 {
                return true;
            }
            if ext && piece.w > 0.0 && (piece.lambda + log(x)) + z > piece.ln_w {
                return true;
            }
            if cm.abs() == f64::INFINITY {
                cm
            } else {
                (u0 * exp(-z) + cm) - (m * piece.rho_d) * x
            }
        };
        // L6
        if u.is_nan() {
            self.poison = true;
            return false;
        }
        // L7
        u <= 0.0
    }

    /// X: a piece of at most `rem` seconds between the limits with the output heading towards the
    /// one on side `dir`, from the output `w0`. Returns its length and whether the output passed the
    /// limit at its end.
    fn cross(&mut self, dir: f64, rem: f64, w0: f64) -> (f64, bool) {
        // X1
        if self.crossed(dir, w0, rem) {
            return (locate(|s| self.crossed(dir, w0, s), rem), true);
        }
        // X2
        (rem, false)
    }

    /// K: whether the output is beyond the limit on side `dir` by `s` seconds.
    fn crossed(&mut self, dir: f64, w0: f64, s: f64) -> bool {
        in_tests!(trace::predicate(););
        // K1
        let mut delta = self.ramp(s);
        // K2
        if self.d != 0.0 {
            delta -= self.d * (-expm1(-self.b(s)));
        }
        // K3
        let w = w0 + delta;
        // K4
        if w.is_nan() {
            self.poison = true;
            return false;
        }
        // K5
        if dir > 0.0 { w > self.hi } else { w < self.lo }
    }

    /// P: a phase of `length` seconds, in which the output between the limits moves one way only,
    /// `dir`. Takes the regime at its start and returns the one at its end.
    fn phase(&mut self, dir: f64, length: f64, mut reg: f64) -> f64 {
        in_tests!(trace::phase(););
        // P1
        let mut rem = length;
        let mut entered = false;
        let mut w0 = None;
        if reg != 0.0 && dir == -reg {
            let m = reg;
            let (t, gone, eps0) = self.leave(m, rem);
            if gone {
                // P2
                in_tests!(trace::switched(););
                if t > 0.0 {
                    self.x += self.gain(t, eps0);
                }
                if self.dterm {
                    self.d = self.limit_less_p(m) - self.x;
                }
                reg = 0.0;
                w0 = Some(self.limit(m));
                rem -= t;
            } else {
                // P3
                self.x += self.gain(rem, eps0);
                self.decay(rem);
                return reg;
            }
        }
        // P4
        if reg == 0.0 && rem > 0.0 && dir != 0.0 {
            let w0 = w0.unwrap_or((self.y_p + self.d) + self.x);
            let (t, over) = self.cross(dir, rem, w0);
            if over {
                // P5
                in_tests!(trace::switched(););
                self.x += self.ramp(t);
                if self.dterm {
                    self.d = self.limit_less_p(dir) - self.x;
                }
                reg = dir;
                entered = true;
                rem -= t;
            } else {
                // P6
                self.x += self.ramp(rem);
                self.decay(rem);
                return reg;
            }
        }
        // P7
        if reg != 0.0 && rem > 0.0 {
            let eps0 = if entered { 0.0 } else { self.excess(reg) };
            self.x += self.gain(rem, eps0);
            self.decay(rem);
        }
        // P8
        reg
    }
}

/// C3: `+1` for a positive value, `-1` for a negative one, `+0` for either zero.
fn sign3(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// A product with its exponent apart: `±m 2^exponent`, with `m` in `[0.5, 1)`, or `m = 0` for a
/// product with a zero factor.
#[derive(Clone, Copy, Debug)]
struct Product {
    negative: bool,
    m: f64,
    /// Below `2^15` in magnitude for every list of the listing (C7): a list has at most nine
    /// factors, and each moves it by at most 1075.
    exponent: i32,
}

/// H1, `XPROD`: the product of `nums` over the product of `dens`, one factor after another in the
/// order given, each rounded once to 53 bits. Nothing overflows or underflows on the way.
///
/// `dens` are finite and positive. A non-finite factor passes through `frexp` unchanged (C3).
fn xprod(nums: &[f64], dens: &[f64]) -> Product {
    in_tests!(trace::product(););
    // H1.1
    let (mut negative, mut zero) = (false, false);
    for &x in nums {
        if x.is_sign_negative() {
            negative = !negative;
        }
        if x == 0.0 {
            zero = true;
        }
    }
    // H1.2
    if zero {
        return Product {
            negative,
            m: 0.0,
            exponent: 0,
        };
    }
    // H1.3
    let (mut m, mut exponent) = (0.5, 1);
    // H1.4
    for &x in nums {
        let (f, p) = frexp(x.abs());
        let (rest, q) = frexp(m * f);
        m = rest;
        exponent = exponent + p + q;
    }
    // H1.5
    for &y in dens {
        let (f, p) = frexp(y);
        let (rest, q) = frexp(m / f);
        m = rest;
        exponent = exponent + q - p;
    }
    // H1.6
    Product {
        negative,
        m,
        exponent,
    }
}

/// H2, `Q`: the value of a product. It is infinite or zero only where the product itself is out of
/// range, and rounds once more only where the result is subnormal.
fn q(nums: &[f64], dens: &[f64]) -> f64 {
    // H2.1
    let Product {
        negative,
        m,
        exponent,
    } = xprod(nums, dens);
    // H2.2
    let v = if m == 0.0 {
        0.0
    } else if exponent > 1024 {
        f64::INFINITY
    } else if exponent < -1074 {
        0.0
    } else {
        scalbn(m, exponent)
    };
    // H2.3
    if negative { -v } else { v }
}

/// H3, `LNQ`: the natural logarithm of the magnitude of a non-zero product, which exists where the
/// product itself is out of range.
fn lnq(nums: &[f64], dens: &[f64]) -> f64 {
    // H3.1
    let Product { m, exponent, .. } = xprod(nums, dens);
    // H3.2
    f64::from(exponent) * LN2 + log(m)
}

/// H4, `LOCATE`: the smallest double at which `holds` is true, by halving the interval of bit
/// patterns between `+0` and `end`. For positive doubles the order of the patterns is the order of
/// the values (C6).
///
/// Call it only after `holds(end)` was true. `holds` is never evaluated at `+0`, and at most 63
/// times.
fn locate(mut holds: impl FnMut(f64) -> bool, end: f64) -> f64 {
    in_tests!(trace::bisection(););
    // H4.1
    let (mut lo, mut hi) = (0u64, end.to_bits());
    // H4.2
    while hi - lo > 1 {
        in_tests!(trace::halving(););
        let mid = (lo + hi) / 2;
        if holds(f64::from_bits(mid)) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    // H4.3
    f64::from_bits(hi)
}

/// H5, `SHAPE`: `v (1 - exp(-z)) / z`, which is `(1 - exp(-z)) / dq` when `z = v dq`.
fn shape(v: f64, z: f64, dq: f64) -> f64 {
    // H5.1
    if z == 0.0 {
        return v;
    }
    in_tests!(trace::compared(trace::Threshold::UnitShape, z, 1.0););
    // H5.2
    if z <= 1.0 {
        return v * (-expm1(-z) / z);
    }
    // H5.3
    -expm1(-z) / dq
}
