//! What the tests observe of a step: a count of the calls of `exp`, `expm1` and `log`, of the
//! products and of the halvings of a bisection, and a record of the decisions the note defines.
//!
//! This module exists in the crate's test build alone. There the kernel calls the three functions
//! below, each of which counts the call and hands it to the same function of [`crate::math`], so
//! what is counted is the kernel itself and its results are the engine's. The counts are per
//! thread, so tests that run side by side do not disturb each other.

use core::cell::RefCell;

use crate::math;

/// A comparison of the listing whose two sides a named case makes exactly equal (section 11, item 3
/// of the note).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Threshold {
    /// `a = 1` in G2.
    UnitStepInGain,
    /// `a = 1` in L2.
    UnitStepInLeave,
    /// `z = 1` in H5.
    UnitShape,
    /// `t_σ = h` in I11.
    SecondPhase,
    /// `u₀ = 0` in V2.
    NoExcess,
}

/// What one step did.
#[derive(Clone, Debug, Default)]
pub(super) struct Trace {
    /// Calls of `exp`, `expm1` and `log`.
    pub(super) maths_calls: u32,
    /// Calls of `XPROD`.
    pub(super) products: u32,
    /// Evaluations of `LEFT` and `CROSSED`.
    pub(super) predicates: u32,
    /// The halvings of each bisection of the step, in order.
    pub(super) bisections: Vec<u32>,
    /// The phases of the step (P): at most two, and none where the limits are equal.
    pub(super) phases: u32,
    /// P2 with `gone` true and P5 with `over` true: the switch count of section 3 of the note.
    pub(super) switches: u32,
    /// The regime at the end of the step; `None` where the limits are equal.
    pub(super) end_regime: Option<f64>,
    /// Whether the step took the prescale of I4.
    pub(super) prescaled: bool,
    /// The thresholds at which the step met exact equality.
    pub(super) equalities: Vec<Threshold>,
}

std::thread_local! {
    static TRACE: RefCell<Trace> = RefCell::default();
}

fn record(change: impl FnOnce(&mut Trace)) {
    TRACE.with_borrow_mut(change);
}

/// Runs `step` and returns its result with what it did.
pub(super) fn traced<T>(step: impl FnOnce() -> T) -> (T, Trace) {
    TRACE.take();
    let result = step();
    (result, TRACE.take())
}

pub(super) fn exp(x: f64) -> f64 {
    record(|trace| trace.maths_calls += 1);
    math::exp(x)
}

pub(super) fn expm1(x: f64) -> f64 {
    record(|trace| trace.maths_calls += 1);
    math::expm1(x)
}

pub(super) fn log(x: f64) -> f64 {
    record(|trace| trace.maths_calls += 1);
    math::log(x)
}

pub(super) fn product() {
    record(|trace| trace.products += 1);
}

pub(super) fn predicate() {
    record(|trace| trace.predicates += 1);
}

pub(super) fn bisection() {
    record(|trace| trace.bisections.push(0));
}

pub(super) fn halving() {
    record(|trace| {
        if let Some(halvings) = trace.bisections.last_mut() {
            *halvings += 1;
        }
    });
}

pub(super) fn prescaled() {
    record(|trace| trace.prescaled = true);
}

pub(super) fn phase() {
    record(|trace| trace.phases += 1);
}

pub(super) fn switched() {
    record(|trace| trace.switches += 1);
}

pub(super) fn ended(regime: f64) {
    record(|trace| trace.end_regime = Some(regime));
}

pub(super) fn compared(threshold: Threshold, value: f64, against: f64) {
    if value == against {
        record(|trace| trace.equalities.push(threshold));
    }
}
