//! Model seconds from a clock that counts nanoseconds.

const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// Model seconds of a signed nanosecond offset from the run's origin.
///
/// Subtract the origin in integers, then call this: `seconds_from_nanos(now - origin)`. The whole
/// seconds and the remaining nanoseconds over `1e9` are each rounded once, to nearest, and then
/// added with one more rounding. The remainder is never negative, so a time before the origin has
/// negative whole seconds. This is the formula `oce-replay` uses for its time columns.
///
/// Every `i128` gives a finite number. A clock far from its origin cannot tell neighbouring
/// nanoseconds apart: one unit in the last place is 2.4e-7 s at UNIX epoch seconds, and 3.7e-9 s a
/// year into a run whose origin is its start.
///
/// ```
/// use oce_cadence::seconds_from_nanos;
///
/// assert_eq!(seconds_from_nanos(1_500_000_000), 1.5);
/// assert_eq!(seconds_from_nanos(-250_000_000), -0.25);
/// ```
#[must_use]
#[allow(clippy::cast_precision_loss)] // The documented conversions round to nearest.
pub fn seconds_from_nanos(offset: i128) -> f64 {
    let whole = offset.div_euclid(NANOS_PER_SECOND);
    let rest = offset.rem_euclid(NANOS_PER_SECOND);
    whole as f64 + (rest as f64) / 1e9
}
