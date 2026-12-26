//! Whether a default that a class computes from the parameters a model gives is one the class
//! admits (issue #1338).
//!
//! A class rule ([`crate::ParamRule`]) judges a value that the model gives, and says nothing about
//! a parameter that the model leaves out. Most defaults are literals inside their limits, but some
//! are computed ([`crate::DefaultSource::Derived`]), and the source's limits hold for the result
//! too. The load gate (`oce-validate`) and the parameter change on a stopped engine (`oce-api`)
//! both ask [`derived_default_fault`], so a value and the same value left to its default are
//! judged alike, whichever parameter changes.
//!
//! One class is covered: `CDL.Reals.LimitSlewRate`, whose `Td` is ten times its
//! `raisingSlewRate`. Its other computed default, `fallingSlewRate = -raisingSlewRate`, is inside
//! its limit whenever `raisingSlewRate` is.

use crate::reals_filters::LIMIT_SLEW_RATE_TD_PER_RATE;
use crate::slew_rate_limits::{SMALLEST_SLEW_RATE, SMALLEST_TIME_CONSTANT};

/// A parameter that a model leaves out and whose computed default its class does not admit.
///
/// ```compile_fail,E0639
/// use oce_blocks::DerivedDefaultFault;
/// fn rebuild(row: DerivedDefaultFault) { let _ = DerivedDefaultFault { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::DerivedDefaultFault;
/// fn inspect(row: DerivedDefaultFault) { let DerivedDefaultFault { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DerivedDefaultFault {
    /// The parameter that the model leaves out.
    pub name: &'static str,
    /// How the class computes it, as its [`crate::DefaultSource::Derived`] formula has it.
    pub formula: &'static str,
    /// What the formula gives for the model's values: below [`Self::min`], or infinite.
    pub value: f64,
    /// The smallest value that the class admits.
    pub min: f64,
}

/// The computed default of the class `class_path` that is outside the class's limits, or `None`.
///
/// `given` returns the value that the model gives a parameter, or `None` where it leaves the
/// parameter out; a value of another kind than Real is answered with a NaN. A default is judged
/// only when the parameter it is computed from is inside its own limit, so that one wrong value is
/// one finding. `None` for an unregistered class and for one that the module documentation does
/// not name. Total; never panics.
///
/// ```
/// use oce_blocks::derived_default_fault;
/// let rate = |rate: f64| move |name: &str| (name == "raisingSlewRate").then_some(rate);
/// let class = "CDL.Reals.LimitSlewRate";
/// assert_eq!(derived_default_fault(class, rate(1.0)), None);
/// // `Td` is 1e-19 s here, and the source admits 1e-15 s and more.
/// assert_eq!(derived_default_fault(class, rate(1e-20)).unwrap().name, "Td");
/// ```
#[must_use]
pub fn derived_default_fault(
    class_path: &str,
    given: impl Fn(&str) -> Option<f64>,
) -> Option<DerivedDefaultFault> {
    if class_path != "CDL.Reals.LimitSlewRate" || given("Td").is_some() {
        return None;
    }
    let rate = given("raisingSlewRate").filter(|&rate| rate >= SMALLEST_SLEW_RATE)?;
    let td = rate * LIMIT_SLEW_RATE_TD_PER_RATE;
    (td < SMALLEST_TIME_CONSTANT || !td.is_finite()).then_some(DerivedDefaultFault {
        name: "Td",
        formula: "raisingSlewRate * 10.0",
        value: td,
        min: SMALLEST_TIME_CONSTANT,
    })
}
