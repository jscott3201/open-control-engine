//! How a message of the parameter rules writes a Real: a limit, a given value, a value worked out
//! (issue #1434).

/// The smallest size written in plain digits, `0.0001`.
const SMALLEST_PLAIN: f64 = 1e-4;

/// The first size above the plain ones. Every Integer that a Real parameter can hold exactly, up to 2^53
/// in magnitude, is below it.
const FIRST_NOT_PLAIN: f64 = 1e16;

/// `value` as a message shows it: plain digits for a size from `0.0001` to below `1e16`, and the
/// exponent form outside that (`1e-37`, `-1.7976931348623157e308`). A whole number has no `.0`.
///
/// The sizes are those between which Rust writes a Real in plain digits with `{:?}`, the form of the
/// bounds in the catalog, so a limit is spelled alike in both apart from that `.0`.
///
/// The text is the shortest that reads back to the same bits, and that holds for `-0`, the subnormal
/// numbers and the infinities (`inf`) too. Any NaN is `NaN`, whatever its bits. Total and panic-free.
pub(super) fn number_text(value: f64) -> String {
    let size = value.abs();
    // Zero and NaN have no exponent form to prefer; that of an infinity is `inf` as well.
    if size > 0.0 && !(SMALLEST_PLAIN..FIRST_NOT_PLAIN).contains(&size) {
        format!("{value:e}")
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
#[path = "number_text_tests.rs"]
mod tests;
