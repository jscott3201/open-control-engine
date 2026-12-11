//! Closed vocabulary of intermediate Real operations.

/// Public identifier for an intermediate on the active equation path, interpreted with
/// the class and engine version in the diagnostic. Existing numeric IDs do not move.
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

macro_rules! names {
    ($($site:ident => $label:literal),+ $(,)?) => {
        impl NumericExpression {
            /// All identifiers in ID order.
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

names! {
    AngularFrequency => "angular-frequency",
    CheckpointDifference => "checkpoint-difference",
    CheckpointFraction => "checkpoint-fraction",
    CheckpointIncrement => "checkpoint-increment",
    ClockTolerance => "clock-tolerance",
    CycleIndex => "cycle-index",
    DecimalFactor => "decimal-factor",
    DelayElapsedTime => "delay-elapsed-time",
    DelayThreshold => "delay-threshold",
    DelayedTime => "delayed-time",
    DerivativeDifference => "derivative-difference",
    DerivativeGain => "derivative-gain",
    DerivativeScale => "derivative-scale",
    DerivativeSeed => "derivative-seed",
    DerivativeSeedOffset => "derivative-seed-offset",
    DerivativeSeedProduct => "derivative-seed-product",
    DerivativeTerm => "derivative-term",
    DerivativeTime => "derivative-time",
    DryAirEnthalpy => "dry-air-enthalpy",
    DryBulbTerm => "dry-bulb-term",
    DutyChange => "duty-change",
    DwellGap => "dwell-gap",
    ElapsedTime => "elapsed-time",
    ElapsedWindows => "elapsed-windows",
    EndTime => "end-time",
    FallingStep => "falling-step",
    FilterIncrement => "filter-increment",
    FilterNumerator => "filter-numerator",
    FilterStepRatio => "filter-step-ratio",
    FilteredValue => "filtered-value",
    FoldedPhase => "folded-phase",
    HoldElapsedTime => "hold-elapsed-time",
    HoldIncrement => "hold-increment",
    HoldTimer => "hold-timer",
    HumidityRatio => "humidity-ratio",
    HumiditySquareRoot => "humidity-square-root",
    HumidityToPower15 => "humidity-to-power-15",
    IcePressureExponent => "ice-pressure-exponent",
    IcePressurePowerNegative125 => "ice-pressure-power-negative-125",
    IcePressurePowerNegative15 => "ice-pressure-power-negative-15",
    IcePressureTermNegative125 => "ice-pressure-term-negative-125",
    IcePressureTermNegative15 => "ice-pressure-term-negative-15",
    IceSublimationPressure => "ice-sublimation-pressure",
    IntegerTableEntry => "integer-table-entry",
    IntegralIncrement => "integral-increment",
    IntegralSum => "integral-sum",
    Intercept => "intercept",
    InterpolatedIntegral => "interpolated-integral",
    InterpolatedValue => "interpolated-value",
    InterpolationFraction => "interpolation-fraction",
    LiquidPressureExponentTerm => "liquid-pressure-exponent-term",
    LiquidSaturationPressure => "liquid-saturation-pressure",
    LogVaporPressure => "log-vapor-pressure",
    LowerHysteresisThreshold => "lower-hysteresis-threshold",
    MinimumCyclePeriod => "minimum-cycle-period",
    MoistureContribution => "moisture-contribution",
    Multiple => "multiple",
    NormalizedError => "normalized-error",
    OffsetTime => "offset-time",
    PercentHumidity => "percent-humidity",
    PeriodicRange => "periodic-range",
    PeriodicTableTime => "periodic-table-time",
    Phase => "phase",
    PhaseAdvance => "phase-advance",
    PressureDifference => "pressure-difference",
    PreviousMaximum => "previous-maximum",
    ProofTimerElapsedTime => "proof-timer-elapsed-time",
    ProportionalPlusDerivative => "proportional-plus-derivative",
    ProportionalTerm => "proportional-term",
    Quotient => "quotient",
    RampIncrement => "ramp-increment",
    RampProduct => "ramp-product",
    ResetIntegralTerm => "reset-integral-term",
    Rise => "rise",
    RisingStep => "rising-step",
    Run => "run",
    SampleBoundary => "sample-boundary",
    SampleBoundaryOffset => "sample-boundary-offset",
    SampleClockTolerance => "sample-clock-tolerance",
    SampleElapsedTime => "sample-elapsed-time",
    SampleIndex => "sample-index",
    SamplePhase => "sample-phase",
    SamplePhaseMultiple => "sample-phase-multiple",
    SamplePhaseQuotient => "sample-phase-quotient",
    SampleSum => "sample-sum",
    ScaledInput => "scaled-input",
    ScaledPhase => "scaled-phase",
    ScaledTableTime => "scaled-table-time",
    SegmentDuration => "segment-duration",
    SegmentElapsedTime => "segment-elapsed-time",
    SetpointMinusMeasurement => "setpoint-minus-measurement",
    ShiftInPeriods => "shift-in-periods",
    Slope => "slope",
    SlopeTimesLimitedInput => "slope-times-limited-input",
    SlopeTimesX2 => "slope-times-x2",
    SolarEventSeconds => "solar-event-seconds",
    SolarEventTime => "solar-event-time",
    StageDeadline => "stage-deadline",
    Sum => "sum",
    TableDifference => "table-difference",
    TableElapsedTime => "table-elapsed-time",
    TableIncrement => "table-increment",
    TemperaturePlusHumidity => "temperature-plus-humidity",
    TimeSinceAnchor => "time-since-anchor",
    TimerThreshold => "timer-threshold",
    UnixTime => "unix-time",
    UnlimitedOutput => "unlimited-output",
    UpperHysteresisThreshold => "upper-hysteresis-threshold",
    VaporEnthalpy => "vapor-enthalpy",
    VaporPressure => "vapor-pressure",
    WeightedFilterInput => "weighted-filter-input",
    WeightedSum => "weighted-sum",
    WeightedTerm => "weighted-term",
    WholePeriods => "whole-periods",
    WindowClockTolerance => "window-clock-tolerance",
    WindowIntegral => "window-integral",
    IntegralSlope => "integral-slope",
    AntiWindupNumerator => "anti-windup-numerator",
    AntiWindupDenominator => "anti-windup-denominator",
    AntiWindupCorrection => "anti-windup-correction",
    CorrectedIntegralError => "corrected-integral-error",
    IntegralGain => "integral-gain",
    SampleDifference => "sample-difference",
    FirstSampleCutoff => "first-sample-cutoff",
}

/// Identifies an arithmetic site independently of its address or diagnostic spelling.
/// Values are explicit: adding an operation does not renumber an existing site.
///
/// ```compile_fail,E0004
/// use oce_blocks::numeric::Expression::{self, *};
/// fn inspect(value: Expression) {
///     match value {
///         AngularFrequency | CheckpointDifference | CheckpointFraction
///         | CheckpointIncrement | ClockTolerance | CycleIndex | DecimalFactor
///         | DelayElapsedTime | DelayThreshold | DelayedTime | DerivativeDifference
///         | DerivativeGain | DerivativeScale | DerivativeSeed
///         | DerivativeSeedOffset | DerivativeSeedProduct | DerivativeTerm
///         | DerivativeTime | DryAirEnthalpy | DryBulbTerm | DutyChange | DwellGap
///         | ElapsedTime | ElapsedWindows | EndTime | FallingStep | FilterIncrement
///         | FilterNumerator | FilterStepRatio | FilteredValue | FoldedPhase
///         | HoldElapsedTime | HoldIncrement | HoldTimer | HumidityRatio
///         | HumiditySquareRoot | HumidityToPower15 | IcePressureExponent
///         | IcePressurePowerNegative125 | IcePressurePowerNegative15
///         | IcePressureTermNegative125 | IcePressureTermNegative15
///         | IceSublimationPressure | IntegerTableEntry | IntegralIncrement
///         | IntegralSum | Intercept | InterpolatedIntegral | InterpolatedValue
///         | InterpolationFraction | LiquidPressureExponentTerm
///         | LiquidSaturationPressure | LogVaporPressure | LowerHysteresisThreshold
///         | MinimumCyclePeriod | MoistureContribution | Multiple | NormalizedError
///         | OffsetTime | PercentHumidity | PeriodicRange | PeriodicTableTime
///         | Phase | PhaseAdvance | PressureDifference | PreviousMaximum
///         | ProofTimerElapsedTime | ProportionalPlusDerivative | ProportionalTerm
///         | Quotient | RampIncrement | RampProduct | ResetIntegralTerm | Rise
///         | RisingStep | Run | SampleBoundary | SampleBoundaryOffset
///         | SampleClockTolerance | SampleElapsedTime | SampleIndex | SamplePhase
///         | SamplePhaseMultiple | SamplePhaseQuotient | SampleSum | ScaledInput
///         | ScaledPhase | ScaledTableTime | SegmentDuration | SegmentElapsedTime
///         | SetpointMinusMeasurement | ShiftInPeriods | Slope
///         | SlopeTimesLimitedInput | SlopeTimesX2 | SolarEventSeconds
///         | SolarEventTime | StageDeadline | Sum | TableDifference
///         | TableElapsedTime | TableIncrement | TemperaturePlusHumidity
///         | TimeSinceAnchor | TimerThreshold | UnixTime | UnlimitedOutput
///         | UpperHysteresisThreshold | VaporEnthalpy | VaporPressure
///         | WeightedFilterInput | WeightedSum | WeightedTerm | WholePeriods
///         | WindowClockTolerance | WindowIntegral | IntegralSlope
///         | AntiWindupNumerator | AntiWindupDenominator | AntiWindupCorrection
///         | CorrectedIntegralError | IntegralGain | SampleDifference
///         | FirstSampleCutoff => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_blocks::numeric::Expression::{self, *};
/// fn inspect(value: Expression) {
///     match value {
///         AngularFrequency | CheckpointDifference | CheckpointFraction
///         | CheckpointIncrement | ClockTolerance | CycleIndex | DecimalFactor
///         | DelayElapsedTime | DelayThreshold | DelayedTime | DerivativeDifference
///         | DerivativeGain | DerivativeScale | DerivativeSeed
///         | DerivativeSeedOffset | DerivativeSeedProduct | DerivativeTerm
///         | DerivativeTime | DryAirEnthalpy | DryBulbTerm | DutyChange | DwellGap
///         | ElapsedTime | ElapsedWindows | EndTime | FallingStep | FilterIncrement
///         | FilterNumerator | FilterStepRatio | FilteredValue | FoldedPhase
///         | HoldElapsedTime | HoldIncrement | HoldTimer | HumidityRatio
///         | HumiditySquareRoot | HumidityToPower15 | IcePressureExponent
///         | IcePressurePowerNegative125 | IcePressurePowerNegative15
///         | IcePressureTermNegative125 | IcePressureTermNegative15
///         | IceSublimationPressure | IntegerTableEntry | IntegralIncrement
///         | IntegralSum | Intercept | InterpolatedIntegral | InterpolatedValue
///         | InterpolationFraction | LiquidPressureExponentTerm
///         | LiquidSaturationPressure | LogVaporPressure | LowerHysteresisThreshold
///         | MinimumCyclePeriod | MoistureContribution | Multiple | NormalizedError
///         | OffsetTime | PercentHumidity | PeriodicRange | PeriodicTableTime
///         | Phase | PhaseAdvance | PressureDifference | PreviousMaximum
///         | ProofTimerElapsedTime | ProportionalPlusDerivative | ProportionalTerm
///         | Quotient | RampIncrement | RampProduct | ResetIntegralTerm | Rise
///         | RisingStep | Run | SampleBoundary | SampleBoundaryOffset
///         | SampleClockTolerance | SampleElapsedTime | SampleIndex | SamplePhase
///         | SamplePhaseMultiple | SamplePhaseQuotient | SampleSum | ScaledInput
///         | ScaledPhase | ScaledTableTime | SegmentDuration | SegmentElapsedTime
///         | SetpointMinusMeasurement | ShiftInPeriods | Slope
///         | SlopeTimesLimitedInput | SlopeTimesX2 | SolarEventSeconds
///         | SolarEventTime | StageDeadline | Sum | TableDifference
///         | TableElapsedTime | TableIncrement | TemperaturePlusHumidity
///         | TimeSinceAnchor | TimerThreshold | UnixTime | UnlimitedOutput
///         | UpperHysteresisThreshold | VaporEnthalpy | VaporPressure
///         | WeightedFilterInput | WeightedSum | WeightedTerm | WholePeriods
///         | WindowClockTolerance | WindowIntegral | IntegralSlope
///         | AntiWindupNumerator | AntiWindupDenominator | AntiWindupCorrection
///         | CorrectedIntegralError | IntegralGain | SampleDifference
///         | FirstSampleCutoff => (),
///         _ => (),
///     }
/// }
/// ```
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Expression {
    /// `angular frequency`.
    AngularFrequency = 0,
    /// `checkpoint difference`.
    CheckpointDifference = 1,
    /// `checkpoint fraction`.
    CheckpointFraction = 2,
    /// `checkpoint increment`.
    CheckpointIncrement = 3,
    /// `clock tolerance`.
    ClockTolerance = 4,
    /// `cycle index`.
    CycleIndex = 5,
    /// `decimal factor`.
    DecimalFactor = 6,
    /// `delay elapsed time`.
    DelayElapsedTime = 7,
    /// `delay threshold`.
    DelayThreshold = 8,
    /// `delayed time`.
    DelayedTime = 9,
    /// `derivative difference`.
    DerivativeDifference = 10,
    /// `derivative gain`.
    DerivativeGain = 11,
    /// `derivative scale`.
    DerivativeScale = 12,
    /// `derivative seed`.
    DerivativeSeed = 13,
    /// `derivative seed offset`.
    DerivativeSeedOffset = 14,
    /// `derivative seed product`.
    DerivativeSeedProduct = 15,
    /// `derivative term`.
    DerivativeTerm = 16,
    /// `derivative time`.
    DerivativeTime = 17,
    /// `dry air enthalpy`.
    DryAirEnthalpy = 18,
    /// `dry bulb term`.
    DryBulbTerm = 19,
    /// `duty change`.
    DutyChange = 20,
    /// `dwell gap`.
    DwellGap = 21,
    /// `elapsed time`.
    ElapsedTime = 22,
    /// `elapsed windows`.
    ElapsedWindows = 23,
    /// `end time`.
    EndTime = 24,
    /// `falling step`.
    FallingStep = 25,
    /// `filter increment`.
    FilterIncrement = 26,
    /// `filter numerator`.
    FilterNumerator = 27,
    /// `filter step ratio`.
    FilterStepRatio = 28,
    /// `filtered value`.
    FilteredValue = 29,
    /// `folded phase`.
    FoldedPhase = 30,
    /// `hold elapsed time`.
    HoldElapsedTime = 31,
    /// `hold increment`.
    HoldIncrement = 32,
    /// `hold timer`.
    HoldTimer = 33,
    /// `humidity ratio`.
    HumidityRatio = 34,
    /// `humidity square root`.
    HumiditySquareRoot = 35,
    /// `humidity to power 1.5`.
    HumidityToPower15 = 36,
    /// `ice pressure exponent`.
    IcePressureExponent = 37,
    /// `ice pressure power -1.25`.
    IcePressurePowerNegative125 = 38,
    /// `ice pressure power -1.5`.
    IcePressurePowerNegative15 = 39,
    /// `ice pressure term -1.25`.
    IcePressureTermNegative125 = 40,
    /// `ice pressure term -1.5`.
    IcePressureTermNegative15 = 41,
    /// `ice sublimation pressure`.
    IceSublimationPressure = 42,
    /// `integer table entry`.
    IntegerTableEntry = 43,
    /// `integral increment`.
    IntegralIncrement = 44,
    /// `integral sum`.
    IntegralSum = 45,
    /// `intercept`.
    Intercept = 46,
    /// `interpolated integral`.
    InterpolatedIntegral = 47,
    /// `interpolated value`.
    InterpolatedValue = 48,
    /// `interpolation fraction`.
    InterpolationFraction = 49,
    /// `liquid pressure exponent term`.
    LiquidPressureExponentTerm = 50,
    /// `liquid saturation pressure`.
    LiquidSaturationPressure = 51,
    /// `log vapor pressure`.
    LogVaporPressure = 52,
    /// `lower hysteresis threshold`.
    LowerHysteresisThreshold = 53,
    /// `minimum cycle period`.
    MinimumCyclePeriod = 54,
    /// `moisture contribution`.
    MoistureContribution = 55,
    /// `multiple`.
    Multiple = 56,
    /// `normalized error`.
    NormalizedError = 57,
    /// `offset time`.
    OffsetTime = 58,
    /// `percent humidity`.
    PercentHumidity = 59,
    /// `periodic range`.
    PeriodicRange = 60,
    /// `periodic table time`.
    PeriodicTableTime = 61,
    /// `phase`.
    Phase = 62,
    /// `phase advance`.
    PhaseAdvance = 63,
    /// `pressure difference`.
    PressureDifference = 64,
    /// `previous maximum`.
    PreviousMaximum = 65,
    /// `proof timer elapsed time`.
    ProofTimerElapsedTime = 66,
    /// `proportional plus derivative`.
    ProportionalPlusDerivative = 67,
    /// `proportional term`.
    ProportionalTerm = 68,
    /// `quotient`.
    Quotient = 69,
    /// `ramp increment`.
    RampIncrement = 70,
    /// `ramp product`.
    RampProduct = 71,
    /// `reset integral term`.
    ResetIntegralTerm = 72,
    /// `rise`.
    Rise = 73,
    /// `rising step`.
    RisingStep = 74,
    /// `run`.
    Run = 75,
    /// `sample boundary`.
    SampleBoundary = 76,
    /// `sample boundary offset`.
    SampleBoundaryOffset = 77,
    /// `sample clock tolerance`.
    SampleClockTolerance = 78,
    /// `sample elapsed time`.
    SampleElapsedTime = 79,
    /// `sample index`.
    SampleIndex = 80,
    /// `sample phase`.
    SamplePhase = 81,
    /// `sample phase multiple`.
    SamplePhaseMultiple = 82,
    /// `sample phase quotient`.
    SamplePhaseQuotient = 83,
    /// `sample sum`.
    SampleSum = 84,
    /// `scaled input`.
    ScaledInput = 85,
    /// `scaled phase`.
    ScaledPhase = 86,
    /// `scaled table time`.
    ScaledTableTime = 87,
    /// `segment duration`.
    SegmentDuration = 88,
    /// `segment elapsed time`.
    SegmentElapsedTime = 89,
    /// `setpoint minus measurement`.
    SetpointMinusMeasurement = 90,
    /// `shift in periods`.
    ShiftInPeriods = 91,
    /// `slope`.
    Slope = 92,
    /// `slope times limited input`.
    SlopeTimesLimitedInput = 93,
    /// `slope times x2`.
    SlopeTimesX2 = 94,
    /// `solar event seconds`.
    SolarEventSeconds = 95,
    /// `solar event time`.
    SolarEventTime = 96,
    /// `stage deadline`.
    StageDeadline = 97,
    /// `sum`.
    Sum = 98,
    /// `table difference`.
    TableDifference = 99,
    /// `table elapsed time`.
    TableElapsedTime = 100,
    /// `table increment`.
    TableIncrement = 101,
    /// `temperature plus humidity`.
    TemperaturePlusHumidity = 102,
    /// `time since anchor`.
    TimeSinceAnchor = 103,
    /// `timer threshold`.
    TimerThreshold = 104,
    /// `unix time`.
    UnixTime = 105,
    /// `unlimited output`.
    UnlimitedOutput = 106,
    /// `upper hysteresis threshold`.
    UpperHysteresisThreshold = 107,
    /// `vapor enthalpy`.
    VaporEnthalpy = 108,
    /// `vapor pressure`.
    VaporPressure = 109,
    /// `weighted filter input`.
    WeightedFilterInput = 110,
    /// `weighted sum`.
    WeightedSum = 111,
    /// `weighted term`.
    WeightedTerm = 112,
    /// `whole periods`.
    WholePeriods = 113,
    /// `window clock tolerance`.
    WindowClockTolerance = 114,
    /// `window integral`.
    WindowIntegral = 115,
    /// `integral slope`.
    IntegralSlope = 116,
    /// `anti-windup numerator`.
    AntiWindupNumerator = 117,
    /// `anti-windup denominator`.
    AntiWindupDenominator = 118,
    /// `anti-windup correction`.
    AntiWindupCorrection = 119,
    /// `corrected integral error`.
    CorrectedIntegralError = 120,
    /// `integral gain`.
    IntegralGain = 121,
    /// `sample difference`.
    SampleDifference = 122,
    /// `first sample cutoff`.
    FirstSampleCutoff = 123,
}
