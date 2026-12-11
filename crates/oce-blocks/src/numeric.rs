//! Allocation-free first-fault recording shared by block equations and the evaluator.
//! This is a scheduler instrument, not an execution or input-admission policy.

use core::cell::Cell;

#[path = "numeric_expression.rs"]
mod expression;
pub use expression::{Expression, NumericExpression};

#[path = "numeric_state.rs"]
mod state;
pub use state::observe_live_state;

/// Where a live Real was observed within a block firing.
///
/// Deliberately exhaustive (#367): checked execution must identify each observation site.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Site {
    /// Zero-based resolved input port.
    Input(usize),
    /// Intermediate on the active path through the equation.
    Expression(Expression),
    /// Zero-based resolved output port.
    Output(usize),
    /// Real field, identified by its word offset in this instance's resolved state region.
    State(usize),
}

/// The three non-finite Real classes. NaN payloads do not affect classification.
///
/// Deliberately exhaustive (#367): each non-finite class needs an explicit fault mapping.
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
///
/// ```compile_fail,E0639
/// use oce_blocks::numeric::Fault;
/// fn rebuild(row: Fault) { let _ = Fault { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::numeric::Fault;
/// fn inspect(row: Fault) { let Fault { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fault {
    /// Port or expression which produced the observation.
    pub site: Site,
    /// Classification before masking or conversion.
    pub kind: NonFinite,
}

impl Fault {
    /// Record the observation site and the original non-finite classification.
    #[must_use]
    pub const fn new(site: Site, kind: NonFinite) -> Self {
        Self { site, kind }
    }
}

/// An optional scheduler-owned recording cell. Its default observes nothing.
#[derive(Clone, Copy, Default)]
pub struct Probe<'a> {
    cell: Option<&'a Cell<Option<Fault>>>,
    #[cfg(any(test, feature = "test-probes"))]
    nan_site: Option<Site>,
}

impl<'a> Probe<'a> {
    /// Clear the cell and start a new recording. No later observation replaces its first fault.
    pub fn recording(cell: &'a Cell<Option<Fault>>) -> Self {
        cell.set(None);
        Self {
            cell: Some(cell),
            #[cfg(any(test, feature = "test-probes"))]
            nan_site: None,
        }
    }

    /// Classify the selected observation as NaN in tests. The equation and stored
    /// bits still use the original value, even at the injection site.
    #[cfg(any(test, feature = "test-probes"))]
    #[doc(hidden)]
    pub fn with_nan_at_site(mut self, site: Site) -> Self {
        self.nan_site = Some(site);
        self
    }

    /// Whether this firing observes numeric faults.
    #[inline]
    pub fn enabled(self) -> bool {
        self.cell.is_some()
    }

    /// The first fault, if any.
    #[inline]
    pub fn fault(self) -> Option<Fault> {
        self.cell.and_then(Cell::get)
    }

    /// Whether an earlier observation in this evaluation recorded a fault.
    #[inline]
    pub fn is_faulted(self) -> bool {
        self.cell.is_some_and(|cell| cell.get().is_some())
    }

    /// Observe a live Real without changing its bits or the reference arithmetic.
    #[inline]
    pub fn observe(self, site: Site, value: f64) -> f64 {
        #[cfg(not(any(test, feature = "test-probes")))]
        let observed = value;
        #[cfg(any(test, feature = "test-probes"))]
        let observed = if self.nan_site == Some(site) {
            f64::NAN
        } else {
            value
        };
        if let Some(cell) = self.cell
            && !observed.is_finite()
        {
            record(cell, site, observed);
        }
        value
    }

    #[inline]
    pub(crate) fn real(self, expression: Expression, value: f64) -> f64 {
        self.observe(Site::Expression(expression), value)
    }

    /// Observe a typed write before encoding it in the state arena.
    pub(crate) fn state_bits(self, word: usize, value: f64) -> u64 {
        self.observe(Site::State(word), value).to_bits()
    }
}

#[cold]
#[inline(never)]
fn record(cell: &Cell<Option<Fault>>, site: Site, value: f64) {
    if cell.get().is_none() {
        let kind = if value.is_nan() {
            NonFinite::Nan
        } else if value.is_sign_negative() {
            NonFinite::NegativeInfinity
        } else {
            NonFinite::PositiveInfinity
        };
        cell.set(Some(Fault { site, kind }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_preserves_bits_classifies_nan_encodings_and_resets_reused_cells() {
        let cell = Cell::new(None);
        for (bits, kind) in [
            (0xfff8_0000_0000_0000, NonFinite::Nan),
            (0x7ff0_0000_0000_0001, NonFinite::Nan),
            (0x7ff8_0000_0000_1234, NonFinite::Nan),
            (f64::INFINITY.to_bits(), NonFinite::PositiveInfinity),
            (f64::NEG_INFINITY.to_bits(), NonFinite::NegativeInfinity),
        ] {
            let probe = Probe::recording(&cell);
            for finite in [f64::from_bits(1), -f64::from_bits(1), -0.0, f64::MAX] {
                assert_eq!(
                    probe.observe(Site::Input(0), finite).to_bits(),
                    finite.to_bits()
                );
                assert!(!probe.is_faulted());
            }
            let site = Site::Output(1);
            assert_eq!(probe.observe(site, f64::from_bits(bits)).to_bits(), bits);
            probe.observe(Site::Output(2), f64::INFINITY);
            assert_eq!(probe.fault(), Some(Fault { site, kind }));
            assert!(probe.is_faulted());
        }
    }
}
