//! The two numbers of a finding about a value that a block does not run on.
//!
//! Some classes define what happens to a parameter value outside a limit: they go on with another
//! value and warn. A host that shows such a warning, or acts on it, needs both numbers, and
//! [`ReplacedValue`] holds them, so that it need not read them out of the message.

use std::fmt;

/// The value that a model gives for a parameter and the value that the block runs on in its place.
///
/// Two of them are equal where both values have the same bits: `-0.0` is not `0.0`, because a
/// model that gives the one is not a model that gives the other, and a NaN equals itself. So a
/// [`Diagnostic`](crate::Diagnostic) that carries one still has a total equality.
///
/// Neither value is checked. The message of the finding names the parameter; this record does not.
///
/// ```
/// use oce_diag::ReplacedValue;
///
/// let period = ReplacedValue::new(-4.0, 2.02 * 0.04);
/// assert_eq!((period.given(), period.used()), (-4.0, 0.0808));
/// assert_ne!(ReplacedValue::new(0.0, 1.0), ReplacedValue::new(-0.0, 1.0));
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReplacedValue {
    // Bits, not `f64`, so that equality is total.
    given: u64,
    used: u64,
}

impl ReplacedValue {
    /// The value `given` by the model and the value `used` in its place, bit for bit.
    #[must_use]
    pub const fn new(given: f64, used: f64) -> Self {
        Self {
            given: given.to_bits(),
            used: used.to_bits(),
        }
    }

    /// The value that the model gives, as a load read it or a parameter change set it. An Integer
    /// given for a Real parameter is its Real value.
    #[must_use]
    pub const fn given(self) -> f64 {
        f64::from_bits(self.given)
    }

    /// The value that the block runs on. It is worked out from other values, and a load and a parameter
    /// change refuse those from which it would be infinite, so the engine gives a finite one here.
    #[must_use]
    pub const fn used(self) -> f64 {
        f64::from_bits(self.used)
    }
}

/// Formats the two values as numbers, not as their bits.
impl fmt::Debug for ReplacedValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReplacedValue")
            .field("given", &self.given())
            .field("used", &self.used())
            .finish()
    }
}

#[cfg(test)]
#[path = "replaced_value_tests.rs"]
mod tests;
