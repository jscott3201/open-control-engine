//! Stable identities of advisory warnings produced during evaluation.

/// The reason a block warned, independent of its display text.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum RuntimeWarningCode {
    /// Moving-average checkpoints were coalesced.
    MovingAverageCoalesced,
    /// The derivative clamped its time constant.
    DerivativeTimeConstantClamped,
    /// Both arguments to Atan2 were zero.
    Atan2BothZero,
    /// A logarithm's input was not strictly positive.
    LogDomain,
    /// An extractor had no elements.
    ExtractorEmpty,
    /// An extractor selected the nearest valid index.
    ExtractorIndexClamped,
    /// The calendar time was outside the supported domain.
    CalendarTimeUnavailable,
    /// Sunrise/sunset could not be computed.
    SunRiseSetUnavailable,
    /// An authored Assert received false.
    AssertConditionFalse,
    /// A sample trigger crossed more than one instant.
    SampleTriggerSpan,
}

impl RuntimeWarningCode {
    /// Canonical revision-1 spelling used in replay and host contracts.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MovingAverageCoalesced => "moving-average-coalesced",
            Self::DerivativeTimeConstantClamped => "derivative-time-constant-clamped",
            Self::Atan2BothZero => "atan2-both-zero",
            Self::LogDomain => "log-domain",
            Self::ExtractorEmpty => "extractor-empty",
            Self::ExtractorIndexClamped => "extractor-index-clamped",
            Self::CalendarTimeUnavailable => "calendar-time-unavailable",
            Self::SunRiseSetUnavailable => "sun-rise-set-unavailable",
            Self::AssertConditionFalse => "assert-condition-false",
            Self::SampleTriggerSpan => "sample-trigger-span",
        }
    }

    /// Recognize only exact canonical spellings, without allocation.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::MovingAverageCoalesced,
            Self::DerivativeTimeConstantClamped,
            Self::Atan2BothZero,
            Self::LogDomain,
            Self::ExtractorEmpty,
            Self::ExtractorIndexClamped,
            Self::CalendarTimeUnavailable,
            Self::SunRiseSetUnavailable,
            Self::AssertConditionFalse,
            Self::SampleTriggerSpan,
        ]
        .into_iter()
        .find(|code| code.as_str() == text)
    }

    /// All warning causes for a registry class. Empty for silent and unknown classes.
    #[must_use]
    pub fn for_class(class: &str) -> &'static [Self] {
        match class {
            "CDL.Reals.MovingAverage" => &[Self::MovingAverageCoalesced],
            "CDL.Reals.Derivative" => &[Self::DerivativeTimeConstantClamped],
            "CDL.Reals.Atan2" => &[Self::Atan2BothZero],
            "CDL.Reals.Log" | "CDL.Reals.Log10" => &[Self::LogDomain],
            "CDL.Routing.RealExtractor"
            | "CDL.Routing.BooleanExtractor"
            | "CDL.Routing.IntegerExtractor" => {
                &[Self::ExtractorEmpty, Self::ExtractorIndexClamped]
            }
            "CDL.Reals.Sources.CalendarTime" => &[Self::CalendarTimeUnavailable],
            "CDL.Utilities.SunRiseSet" => &[Self::SunRiseSetUnavailable],
            "CDL.Utilities.Assert" => &[Self::AssertConditionFalse],
            "CDL.Logical.Sources.SampleTrigger" => &[Self::SampleTriggerSpan],
            _ => &[],
        }
    }
}
