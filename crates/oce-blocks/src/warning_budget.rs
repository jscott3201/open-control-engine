//! Per-instance payload of the registry's warning transaction.

use oce_model::{ParamTable, Value};

#[cfg(test)]
#[path = "warning_budget_tests.rs"]
mod tests;

pub(crate) const ATAN2_WARNING: &str =
    "Atan2: inputs u1 and u2 shall not both be zero; returning deterministic libm branch value";
pub(crate) const CALENDAR_WARNING: &str =
    "CalendarTime: invalid reference time or timestamp outside 2010-01-01..2051-01-01";
pub(crate) const DERIVATIVE_WARNING: &str = "Derivative: time-constant input T is NaN or below the 100*eps floor; clamping T_nonZero to 1e-13";
pub(crate) const EXTRACTOR_WARNING: &str = "The extract index is out of the range.";
/// Upstream `Line.mo`'s assert message without its `" in " + getInstanceName()` suffix.
pub(crate) const LINE_WARNING: &str = "x2 must be bigger than x1";
pub(crate) const SOLAR_WARNING: &str =
    "SunRiseSet: invalid coordinates/timezone or no bounded sunrise/sunset solution";

/// Maximum message bytes per attempted frame for a registry instance, or `None` if silent.
/// Every emitting registry instance contributes one record and the length of its class path
/// in addition to these bytes. Extractor warning branches are mutually exclusive. A
/// `MovingAverage` uses one of two texts, and the longer one counts: which one depends on the
/// declared frame period, not on `params`. Neither shadow firings nor seeding publish
/// diagnostics. A `Line` with both limits off is silent. String lengths are UTF-8 byte counts.
#[must_use]
#[doc(hidden)]
pub fn warning_message_bytes(class: &str, params: &ParamTable) -> Option<usize> {
    let message = match class {
        "CDL.Reals.Atan2" => ATAN2_WARNING,
        "CDL.Reals.Log" => crate::reals_transcendental::LOG_DOMAIN_WARNING,
        "CDL.Reals.Log10" => crate::reals_transcendental::LOG10_DOMAIN_WARNING,
        "CDL.Reals.Sources.CalendarTime" => CALENDAR_WARNING,
        "CDL.Routing.RealExtractor"
        | "CDL.Routing.BooleanExtractor"
        | "CDL.Routing.IntegerExtractor" => EXTRACTOR_WARNING,
        "CDL.Reals.Derivative" => DERIVATIVE_WARNING,
        "CDL.Reals.MovingAverage" => crate::reals_moving_average::LONGEST_COALESCED_WARNING,
        "CDL.Logical.Sources.SampleTrigger" => crate::logical::SAMPLE_SPAN_WARNING,
        "CDL.Utilities.SunRiseSet" => SOLAR_WARNING,
        "CDL.Reals.Line" => {
            if !crate::registry::line_from_params(params).checks_support_points() {
                return None;
            }
            LINE_WARNING
        }
        "CDL.Utilities.Assert" => params
            .values
            .iter()
            .find_map(|(name, value)| match value {
                Value::String(text) if name.as_ref() == "message" => Some(text.as_ref()),
                _ => None,
            })
            .unwrap_or(""),
        _ => return None,
    };
    Some(message.len())
}
