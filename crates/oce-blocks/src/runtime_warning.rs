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
    /// A line with either input limit on saw `x2 > x1` false: equal support points, `x2` below
    /// `x1`, or a NaN in either.
    LineSupportPointsNotIncreasing,
}

// The exhaustive forward match also supplies every arm of the reverse lookup.
macro_rules! warning_code_strings {
    ($($variant:ident => $text:literal,)+) => {
        /// Canonical revision-1 spelling used in replay and host contracts.
        #[must_use]
        pub const fn as_str(self) -> &'static str {
            match self {
                $(Self::$variant => $text,)+
            }
        }

        /// Recognize only exact canonical spellings, without allocation.
        #[must_use]
        pub fn parse(text: &str) -> Option<Self> {
            match text {
                $($text => Some(Self::$variant),)+
                _ => None,
            }
        }
    };
}

impl RuntimeWarningCode {
    warning_code_strings! {
        MovingAverageCoalesced => "moving-average-coalesced",
        DerivativeTimeConstantClamped => "derivative-time-constant-clamped",
        Atan2BothZero => "atan2-both-zero",
        LogDomain => "log-domain",
        ExtractorEmpty => "extractor-empty",
        ExtractorIndexClamped => "extractor-index-clamped",
        CalendarTimeUnavailable => "calendar-time-unavailable",
        SunRiseSetUnavailable => "sun-rise-set-unavailable",
        AssertConditionFalse => "assert-condition-false",
        SampleTriggerSpan => "sample-trigger-span",
        LineSupportPointsNotIncreasing => "line-support-points-not-increasing",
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
            "CDL.Reals.Line" => &[Self::LineSupportPointsNotIncreasing],
            _ => &[],
        }
    }
}
