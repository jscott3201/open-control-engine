//! Stable diagnostic identifiers for intermediate Real operations.

/// Public identifier for an intermediate on the active equation path, interpreted with
/// the class and engine version in the diagnostic. Existing numeric IDs do not move, and a removed
/// one leaves a gap: the IDs are not contiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct NumericExpression(Expression);

impl core::fmt::Display for NumericExpression {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<Expression> for NumericExpression {
    fn from(value: Expression) -> Self {
        Self(value)
    }
}

macro_rules! expressions {
    ($(# $doc:tt $site:ident = $id:literal => $label:literal),+ $(,)?) => {
        /// Identifies an arithmetic site independently of its address or diagnostic spelling.
        /// Values are explicit: adding an operation does not renumber an existing site, and the
        /// number of one that was removed is not used again. 25 (`falling-step`), 26
        /// (`filter-increment`) and 74 (`rising-step`) went with the implicit slew step (#1213).
        ///
        /// ```compile_fail,E0004
        /// use oce_blocks::numeric::Expression;
        /// fn inspect(value: Expression) {
        ///     match value {
        #[doc = concat!($("        Expression::", stringify!($site), " => (),\n",)+)]
        ///     }
        /// }
        /// ```
        ///
        /// ```
        /// use oce_blocks::numeric::Expression;
        /// fn inspect(value: Expression) {
        ///     match value {
        #[doc = concat!($("        Expression::", stringify!($site), " => (),\n",)+)]
        ///         _ => (),
        ///     }
        /// }
        /// ```
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum Expression {
            $(# $doc $site = $id,)+
        }

        impl NumericExpression {
            /// All identifiers in ID order. An identifier's index here is not its ID.
            pub const ALL: &'static [Self] = &[$(Self(Expression::$site)),+];
            /// Stable diagnostic spelling.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self.0 { $(Expression::$site => $label),+ }
            }
            /// Numeric diagnostic identifier.
            #[must_use]
            pub const fn id(self) -> u8 { self.0 as u8 }
        }
    }
}

expressions! {
    /// `angular frequency`.
    AngularFrequency = 0 => "angular-frequency",
    /// `checkpoint difference`.
    CheckpointDifference = 1 => "checkpoint-difference",
    /// `checkpoint fraction`.
    CheckpointFraction = 2 => "checkpoint-fraction",
    /// `checkpoint increment`.
    CheckpointIncrement = 3 => "checkpoint-increment",
    /// `clock tolerance`.
    ClockTolerance = 4 => "clock-tolerance",
    /// `cycle index`.
    CycleIndex = 5 => "cycle-index",
    /// `decimal factor`.
    DecimalFactor = 6 => "decimal-factor",
    /// `delay elapsed time`.
    DelayElapsedTime = 7 => "delay-elapsed-time",
    /// `delay threshold`.
    DelayThreshold = 8 => "delay-threshold",
    /// `delayed time`.
    DelayedTime = 9 => "delayed-time",
    /// `derivative difference`.
    DerivativeDifference = 10 => "derivative-difference",
    /// `derivative gain`.
    DerivativeGain = 11 => "derivative-gain",
    /// `derivative scale`.
    DerivativeScale = 12 => "derivative-scale",
    /// `derivative seed`.
    DerivativeSeed = 13 => "derivative-seed",
    /// `derivative seed offset`.
    DerivativeSeedOffset = 14 => "derivative-seed-offset",
    /// `derivative seed product`.
    DerivativeSeedProduct = 15 => "derivative-seed-product",
    /// `derivative term`.
    DerivativeTerm = 16 => "derivative-term",
    /// `derivative time`.
    DerivativeTime = 17 => "derivative-time",
    /// `dry air enthalpy`.
    DryAirEnthalpy = 18 => "dry-air-enthalpy",
    /// `dry bulb term`.
    DryBulbTerm = 19 => "dry-bulb-term",
    /// `duty change`.
    DutyChange = 20 => "duty-change",
    /// `dwell gap`.
    DwellGap = 21 => "dwell-gap",
    /// `elapsed time`.
    ElapsedTime = 22 => "elapsed-time",
    /// `elapsed windows`.
    ElapsedWindows = 23 => "elapsed-windows",
    /// `end time`.
    EndTime = 24 => "end-time",
    /// `filter numerator`.
    FilterNumerator = 27 => "filter-numerator",
    /// `filter step ratio`.
    FilterStepRatio = 28 => "filter-step-ratio",
    /// `filtered value`.
    FilteredValue = 29 => "filtered-value",
    /// `folded phase`.
    FoldedPhase = 30 => "folded-phase",
    /// `hold elapsed time`.
    HoldElapsedTime = 31 => "hold-elapsed-time",
    /// `hold increment`.
    HoldIncrement = 32 => "hold-increment",
    /// `hold timer`.
    HoldTimer = 33 => "hold-timer",
    /// `humidity ratio`.
    HumidityRatio = 34 => "humidity-ratio",
    /// `humidity square root`.
    HumiditySquareRoot = 35 => "humidity-square-root",
    /// `humidity to power 1.5`.
    HumidityToPower15 = 36 => "humidity-to-power-15",
    /// `ice pressure exponent`.
    IcePressureExponent = 37 => "ice-pressure-exponent",
    /// `ice pressure power -1.25`.
    IcePressurePowerNegative125 = 38 => "ice-pressure-power-negative-125",
    /// `ice pressure power -1.5`.
    IcePressurePowerNegative15 = 39 => "ice-pressure-power-negative-15",
    /// `ice pressure term -1.25`.
    IcePressureTermNegative125 = 40 => "ice-pressure-term-negative-125",
    /// `ice pressure term -1.5`.
    IcePressureTermNegative15 = 41 => "ice-pressure-term-negative-15",
    /// `ice sublimation pressure`.
    IceSublimationPressure = 42 => "ice-sublimation-pressure",
    /// `integer table entry`.
    IntegerTableEntry = 43 => "integer-table-entry",
    /// `integral increment`.
    IntegralIncrement = 44 => "integral-increment",
    /// `integral sum`.
    IntegralSum = 45 => "integral-sum",
    /// `intercept`.
    Intercept = 46 => "intercept",
    /// `interpolated integral`.
    InterpolatedIntegral = 47 => "interpolated-integral",
    /// `interpolated value`.
    InterpolatedValue = 48 => "interpolated-value",
    /// `interpolation fraction`.
    InterpolationFraction = 49 => "interpolation-fraction",
    /// `liquid pressure exponent term`.
    LiquidPressureExponentTerm = 50 => "liquid-pressure-exponent-term",
    /// `liquid saturation pressure`.
    LiquidSaturationPressure = 51 => "liquid-saturation-pressure",
    /// `log vapor pressure`.
    LogVaporPressure = 52 => "log-vapor-pressure",
    /// `lower hysteresis threshold`.
    LowerHysteresisThreshold = 53 => "lower-hysteresis-threshold",
    /// `minimum cycle period`.
    MinimumCyclePeriod = 54 => "minimum-cycle-period",
    /// `moisture contribution`.
    MoistureContribution = 55 => "moisture-contribution",
    /// `multiple`.
    Multiple = 56 => "multiple",
    /// `normalized error`.
    NormalizedError = 57 => "normalized-error",
    /// `offset time`.
    OffsetTime = 58 => "offset-time",
    /// `percent humidity`.
    PercentHumidity = 59 => "percent-humidity",
    /// `periodic range`.
    PeriodicRange = 60 => "periodic-range",
    /// `periodic table time`.
    PeriodicTableTime = 61 => "periodic-table-time",
    /// `phase`.
    Phase = 62 => "phase",
    /// `phase advance`.
    PhaseAdvance = 63 => "phase-advance",
    /// `pressure difference`.
    PressureDifference = 64 => "pressure-difference",
    /// `previous maximum`.
    PreviousMaximum = 65 => "previous-maximum",
    /// `proof timer elapsed time`.
    ProofTimerElapsedTime = 66 => "proof-timer-elapsed-time",
    /// `proportional plus derivative`.
    ProportionalPlusDerivative = 67 => "proportional-plus-derivative",
    /// `proportional term`.
    ProportionalTerm = 68 => "proportional-term",
    /// `quotient`.
    Quotient = 69 => "quotient",
    /// `ramp increment`.
    RampIncrement = 70 => "ramp-increment",
    /// `ramp product`.
    RampProduct = 71 => "ramp-product",
    /// `reset integral term`.
    ResetIntegralTerm = 72 => "reset-integral-term",
    /// `rise`.
    Rise = 73 => "rise",
    /// `run`.
    Run = 75 => "run",
    /// `sample boundary`.
    SampleBoundary = 76 => "sample-boundary",
    /// `sample boundary offset`.
    SampleBoundaryOffset = 77 => "sample-boundary-offset",
    /// `sample clock tolerance`.
    SampleClockTolerance = 78 => "sample-clock-tolerance",
    /// `sample elapsed time`.
    SampleElapsedTime = 79 => "sample-elapsed-time",
    /// `sample index`.
    SampleIndex = 80 => "sample-index",
    /// `sample phase`.
    SamplePhase = 81 => "sample-phase",
    /// `sample phase multiple`.
    SamplePhaseMultiple = 82 => "sample-phase-multiple",
    /// `sample phase quotient`.
    SamplePhaseQuotient = 83 => "sample-phase-quotient",
    /// `sample sum`.
    SampleSum = 84 => "sample-sum",
    /// `scaled input`.
    ScaledInput = 85 => "scaled-input",
    /// `scaled phase`.
    ScaledPhase = 86 => "scaled-phase",
    /// `scaled table time`.
    ScaledTableTime = 87 => "scaled-table-time",
    /// `segment duration`.
    SegmentDuration = 88 => "segment-duration",
    /// `segment elapsed time`.
    SegmentElapsedTime = 89 => "segment-elapsed-time",
    /// `setpoint minus measurement`.
    SetpointMinusMeasurement = 90 => "setpoint-minus-measurement",
    /// `shift in periods`.
    ShiftInPeriods = 91 => "shift-in-periods",
    /// `slope`.
    Slope = 92 => "slope",
    /// `slope times limited input`.
    SlopeTimesLimitedInput = 93 => "slope-times-limited-input",
    /// `slope times x2`.
    SlopeTimesX2 = 94 => "slope-times-x2",
    /// `solar event seconds`.
    SolarEventSeconds = 95 => "solar-event-seconds",
    /// `solar event time`.
    SolarEventTime = 96 => "solar-event-time",
    /// `stage deadline`.
    StageDeadline = 97 => "stage-deadline",
    /// `sum`.
    Sum = 98 => "sum",
    /// `table difference`.
    TableDifference = 99 => "table-difference",
    /// `table elapsed time`.
    TableElapsedTime = 100 => "table-elapsed-time",
    /// `table increment`.
    TableIncrement = 101 => "table-increment",
    /// `temperature plus humidity`.
    TemperaturePlusHumidity = 102 => "temperature-plus-humidity",
    /// `time since anchor`.
    TimeSinceAnchor = 103 => "time-since-anchor",
    /// `timer threshold`.
    TimerThreshold = 104 => "timer-threshold",
    /// `unix time`.
    UnixTime = 105 => "unix-time",
    /// `unlimited output`.
    UnlimitedOutput = 106 => "unlimited-output",
    /// `upper hysteresis threshold`.
    UpperHysteresisThreshold = 107 => "upper-hysteresis-threshold",
    /// `vapor enthalpy`.
    VaporEnthalpy = 108 => "vapor-enthalpy",
    /// `vapor pressure`.
    VaporPressure = 109 => "vapor-pressure",
    /// `weighted filter input`.
    WeightedFilterInput = 110 => "weighted-filter-input",
    /// `weighted sum`.
    WeightedSum = 111 => "weighted-sum",
    /// `weighted term`.
    WeightedTerm = 112 => "weighted-term",
    /// `whole periods`.
    WholePeriods = 113 => "whole-periods",
    /// `window clock tolerance`.
    WindowClockTolerance = 114 => "window-clock-tolerance",
    /// `window integral`.
    WindowIntegral = 115 => "window-integral",
    /// `integral slope`.
    IntegralSlope = 116 => "integral-slope",
    /// `anti-windup numerator`.
    AntiWindupNumerator = 117 => "anti-windup-numerator",
    /// `anti-windup denominator`.
    AntiWindupDenominator = 118 => "anti-windup-denominator",
    /// `anti-windup correction`.
    AntiWindupCorrection = 119 => "anti-windup-correction",
    /// `corrected integral error`.
    CorrectedIntegralError = 120 => "corrected-integral-error",
    /// `integral gain`.
    IntegralGain = 121 => "integral-gain",
    /// `sample difference`.
    SampleDifference = 122 => "sample-difference",
    /// `first sample cutoff`.
    FirstSampleCutoff = 123 => "first-sample-cutoff",
}
