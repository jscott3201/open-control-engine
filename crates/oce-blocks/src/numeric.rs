//! Allocation-free first-fault recording shared by block equations and the evaluator.
//! This is a scheduler instrument, not an execution or input-admission policy.

use core::cell::Cell;

/// Where a live Real was observed within a block firing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Site {
    /// Zero-based resolved input port.
    Input(usize),
    /// Intermediate on the active path through the equation.
    Expression(&'static str),
    /// Zero-based resolved output port.
    Output(usize),
}

/// The three non-finite Real classes. NaN payloads do not affect classification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NonFinite {
    /// Not a number.
    Nan,
    /// Positive infinity.
    PositiveInfinity,
    /// Negative infinity.
    NegativeInfinity,
}

/// The first live non-finite Real within a firing, in evaluation order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fault {
    /// Port or expression which produced the observation.
    pub site: Site,
    /// Classification before masking or conversion.
    pub kind: NonFinite,
}

/// An optional scheduler-owned recording cell. Its default observes nothing.
#[derive(Clone, Copy, Default)]
pub struct Probe<'a>(Option<&'a Cell<Option<Fault>>>);

impl<'a> Probe<'a> {
    /// Attach a cell, initially empty. No later observation replaces the first fault.
    pub fn recording(cell: &'a Cell<Option<Fault>>) -> Self {
        Self(Some(cell))
    }

    /// Whether this firing observes numeric faults.
    pub fn enabled(self) -> bool {
        self.0.is_some()
    }

    /// The first fault, if any.
    pub fn fault(self) -> Option<Fault> {
        self.0.and_then(Cell::get)
    }

    /// Observe a live Real without changing its bits or the reference arithmetic.
    #[inline]
    pub fn observe(self, site: Site, value: f64) -> f64 {
        if let Some(cell) = self.0
            && !value.is_finite()
            && cell.get().is_none()
        {
            let kind = if value.is_nan() {
                NonFinite::Nan
            } else if value.is_sign_negative() {
                NonFinite::NegativeInfinity
            } else {
                NonFinite::PositiveInfinity
            };
            cell.set(Some(Fault { site, kind }));
        }
        value
    }

    #[inline]
    pub(crate) fn real(self, expression: &'static str, value: f64) -> f64 {
        self.observe(Site::Expression(expression), value)
    }
}
