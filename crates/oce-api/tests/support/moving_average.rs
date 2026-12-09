//! Independent first-window divisor for the G36 fan pressure trace oracles.

/// The frame rule for a positive, finite window (both fan fixtures use 300 s).
pub(crate) fn divisor(t: f64, start: f64, delta: f64) -> f64 {
    let elapsed = t - start;
    let full = if t.is_finite() && start.is_finite() {
        let scale = t.abs().max(start.abs());
        let clock_unit = scale.next_up() - scale;
        let tolerance = (1e-9 + 4.0 * clock_unit / delta).min(0.25);
        elapsed / delta + tolerance >= 1.0
    } else {
        t >= start + delta
    };
    if full { delta } else { elapsed + 1e-3 }
}
