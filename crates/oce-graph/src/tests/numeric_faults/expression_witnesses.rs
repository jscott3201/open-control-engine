//! Reach each public expression on an active equation path. Each scenario first
//! agrees with unchecked execution, then changes only the classification at one site.

use super::{equations::trace_with_probe, *};
use Expression::*;
use Pass::{Emit, Update};
use Value::{Boolean, Integer, Real};
use oce_blocks::numeric::NumericExpression;
use std::collections::BTreeSet;

#[derive(Default)]
struct Witnesses(BTreeSet<u8>);

impl Witnesses {
    fn run(
        &mut self,
        class: &str,
        params: &[(&str, Value)],
        frames: &[(f64, &[Value])],
        pass: Pass,
        expressions: &[Expression],
    ) {
        trace_with_probe(class, params, frames, pass, None, None);
        for &expression in expressions {
            let site = Site::Expression(expression);
            trace_with_probe(
                class,
                params,
                frames,
                pass,
                Some((site, NonFinite::Nan)),
                Some(site),
            );
            self.0.insert(NumericExpression::from(expression).id());
        }
    }

    fn algebra(&mut self) {
        self.run(
            "CDL.Reals.Average",
            &[],
            &[(0., &[Real(1.), Real(2.)])],
            Emit,
            &[Sum],
        );
        self.run(
            "CDL.Reals.Modulo",
            &[],
            &[(0., &[Real(5.), Real(2.)])],
            Emit,
            &[Quotient, Multiple],
        );
        self.run(
            "CDL.Reals.Round",
            &[("n", Integer(1))],
            &[(0., &[Real(2.)])],
            Emit,
            &[DecimalFactor, ScaledInput],
        );
        self.run(
            "CDL.Reals.Line",
            &[],
            &[(0., &[Real(0.), Real(0.), Real(2.), Real(2.), Real(1.)])],
            Emit,
            &[
                Rise,
                Run,
                Slope,
                SlopeTimesX2,
                Intercept,
                SlopeTimesLimitedInput,
            ],
        );
        self.run(
            "CDL.Reals.MultiSum",
            &[("nin", Integer(2))],
            &[(0., &[Real(1.), Real(2.)])],
            Emit,
            &[WeightedTerm, WeightedSum],
        );
        for (class, site) in [
            ("CDL.Reals.Greater", LowerHysteresisThreshold),
            ("CDL.Reals.Less", UpperHysteresisThreshold),
        ] {
            self.run(
                class,
                &[("h", Real(1.)), ("pre_y_start", Boolean(true))],
                &[(0., &[Real(0.), Real(1.)])],
                Emit,
                &[site],
            );
        }
        for (class, t, sites) in [
            (
                "CDL.Psychrometrics.DewPoint_TDryBulPhi",
                300.,
                &[
                    VaporPressure,
                    LiquidPressureExponentTerm,
                    LiquidSaturationPressure,
                    LogVaporPressure,
                ][..],
            ),
            (
                "CDL.Psychrometrics.DewPoint_TDryBulPhi",
                260.,
                &[
                    IcePressurePowerNegative15,
                    IcePressureTermNegative15,
                    IcePressurePowerNegative125,
                    IcePressureTermNegative125,
                    IcePressureExponent,
                    IceSublimationPressure,
                ],
            ),
            (
                "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi",
                300.,
                &[
                    PressureDifference,
                    HumidityRatio,
                    DryAirEnthalpy,
                    VaporEnthalpy,
                    MoistureContribution,
                ],
            ),
            (
                "CDL.Psychrometrics.WetBulb_TDryBulPhi",
                300.,
                &[
                    PercentHumidity,
                    HumiditySquareRoot,
                    DryBulbTerm,
                    TemperaturePlusHumidity,
                    HumidityToPower15,
                ],
            ),
        ] {
            self.run(class, &[], &[(0., &[Real(t), Real(0.5)])], Emit, sites);
        }
    }

    fn sources(&mut self) {
        self.run(
            "CDL.Reals.Sources.CalendarTime",
            &[],
            &[(0., &[])],
            Emit,
            &[OffsetTime, UnixTime],
        );
        self.run(
            "CDL.Reals.Sources.Ramp",
            &[("duration", Real(2.))],
            &[(1., &[])],
            Emit,
            &[EndTime, ElapsedTime, RampProduct, RampIncrement],
        );
        self.run(
            "CDL.Reals.Sources.Sin",
            &[],
            &[(1., &[])],
            Emit,
            &[AngularFrequency, ElapsedTime, PhaseAdvance, Phase],
        );
        self.run(
            "CDL.Logical.Sources.Pulse",
            &[("period", Real(1.)), ("width", Real(0.5))],
            &[(0., &[])],
            Emit,
            &[ShiftInPeriods, WholePeriods, FoldedPhase, ScaledPhase],
        );
        let mut table = vec![
            ("table_1_1", Real(0.)),
            ("table_1_2", Real(0.)),
            ("table_2_1", Real(2.)),
            ("table_2_2", Real(2.)),
        ];
        self.run(
            "CDL.Integers.Sources.TimeTable",
            &table,
            &[(0., &[])],
            Emit,
            &[IntegerTableEntry],
        );
        table.push((
            "extrapolation",
            Value::Enum {
                class: oce_model::EnumClassId::EXTRAPOLATION,
                ordinal: 3,
            },
        ));
        self.run(
            "CDL.Reals.Sources.TimeTable",
            &table,
            &[(3., &[])],
            Emit,
            &[
                ScaledTableTime,
                SegmentDuration,
                SegmentElapsedTime,
                InterpolationFraction,
                TableDifference,
                TableIncrement,
                InterpolatedValue,
                PeriodicRange,
                TableElapsedTime,
                PeriodicTableTime,
            ],
        );
        self.run(
            "CDL.Utilities.SunRiseSet",
            &[("lat", Real(0.)), ("lon", Real(0.)), ("timZon", Real(0.))],
            &[(0., &[])],
            Emit,
            &[SolarEventSeconds, SolarEventTime],
        );
    }

    fn sampling(&mut self) {
        self.run(
            "CDL.Logical.Sources.SampleTrigger",
            &[("period", Real(1.))],
            &[(0., &[]), (0.5, &[])],
            Emit,
            &[
                SamplePhaseQuotient,
                SamplePhaseMultiple,
                SamplePhase,
                SampleElapsedTime,
                SampleIndex,
                SampleBoundaryOffset,
                SampleBoundary,
                SampleClockTolerance,
            ],
        );
        let trigger = [
            (0., &[Real(1.), Boolean(false)][..]),
            (1., &[Real(2.), Boolean(true)]),
        ];
        self.run(
            "CDL.Discrete.TriggeredMax",
            &[],
            &trigger,
            Emit,
            &[PreviousMaximum],
        );
        self.run(
            "CDL.Discrete.TriggeredMovingMean",
            &[("n", Integer(2))],
            &trigger,
            Emit,
            &[SampleSum],
        );
        let period = [("samplePeriod", Real(1.))];
        self.run(
            "CDL.Discrete.FirstOrderHold",
            &period,
            &[(0., &[Real(0.)]), (0.5, &[Real(0.)])],
            Emit,
            &[HoldIncrement],
        );
        self.run(
            "CDL.Discrete.FirstOrderHold",
            &period,
            &[(0., &[Real(0.)]), (1., &[Real(1.)])],
            Update,
            &[FirstSampleCutoff, SampleDifference, Slope],
        );
    }

    fn dynamics(&mut self) {
        let first = [(0., &[Real(1.), Real(1.), Real(2.)][..])];
        let seed = [("y_start", Real(1.))];
        self.run(
            "CDL.Reals.Derivative",
            &seed,
            &first,
            Emit,
            &[
                DerivativeGain,
                DerivativeSeedProduct,
                DerivativeSeedOffset,
                DerivativeSeed,
                DerivativeDifference,
            ],
        );
        self.run(
            "CDL.Reals.Derivative",
            &seed,
            &first,
            Update,
            &[
                FilterStepRatio,
                WeightedFilterInput,
                FilterNumerator,
                FilteredValue,
            ],
        );
        self.run(
            "CDL.Reals.LimitSlewRate",
            &[("Td", Real(1.))],
            &[(0., &[Real(0.)]), (2., &[Real(1.)])],
            Emit,
            &[FilterIncrement, FallingStep, RisingStep],
        );
        let u = &[Real(1.), Real(0.), Boolean(false)][..];
        self.run(
            "CDL.Reals.IntegratorWithReset",
            &[],
            &[(0., u), (1., u)],
            Update,
            &[IntegralSlope, IntegralIncrement, IntegralSum],
        );
        self.run(
            "CDL.Reals.MovingAverage",
            &[("delta", Real(1.5))],
            &[(0., &[Real(0.)]), (1., &[Real(2.)]), (2., &[Real(0.)])],
            Emit,
            &[
                DelayedTime,
                WindowIntegral,
                ElapsedWindows,
                WindowClockTolerance,
                CheckpointDifference,
                CheckpointFraction,
                CheckpointIncrement,
                InterpolatedIntegral,
            ],
        );
    }

    fn timers(&mut self) {
        self.run(
            "CDL.Logical.VariablePulse",
            &[],
            &[(0., &[Real(0.5)]), (1., &[Real(0.5)])],
            Emit,
            &[
                DutyChange,
                MinimumCyclePeriod,
                TimeSinceAnchor,
                CycleIndex,
                ClockTolerance,
            ],
        );
        self.run(
            "CDL.Logical.VariablePulse",
            &[],
            &[(0., &[Real(0.)]), (1., &[Real(1.)])],
            Emit,
            &[HoldElapsedTime, HoldTimer],
        );
        self.run(
            "CDL.Logical.TrueDelay",
            &[("delayTime", Real(4.)), ("delayOnInit", Boolean(true))],
            &[(0., &[Boolean(true)]), (1., &[Boolean(true)])],
            Emit,
            &[DelayElapsedTime, DwellGap],
        );
        let proof = [("debounce", Real(4.)), ("feedbackDelay", Real(5.))];
        self.run(
            "CDL.Logical.Proof",
            &proof,
            &[
                (0., &[Boolean(false), Boolean(false)]),
                (1., &[Boolean(true), Boolean(true)]),
            ],
            Emit,
            &[DelayThreshold],
        );
        self.run(
            "CDL.Logical.Proof",
            &proof,
            &[
                (0., &[Boolean(false), Boolean(true)]),
                (1., &[Boolean(false), Boolean(false)]),
            ],
            Emit,
            &[ProofTimerElapsedTime, TimerThreshold],
        );
        self.run(
            "CDL.Integers.Stage",
            &[("holdDuration", Real(1.))],
            &[(0., &[Real(0.)]), (2., &[Real(1.)])],
            Emit,
            &[StageDeadline],
        );
    }

    fn controllers(&mut self) {
        let first = [(0., &[Real(1.), Real(0.)][..])];
        self.run(
            "CDL.Reals.PID",
            &[],
            &first,
            Emit,
            &[
                SetpointMinusMeasurement,
                NormalizedError,
                ProportionalTerm,
                ProportionalPlusDerivative,
                UnlimitedOutput,
            ],
        );
        self.run(
            "CDL.Reals.PID",
            &[],
            &first,
            Update,
            &[
                AntiWindupNumerator,
                AntiWindupDenominator,
                AntiWindupCorrection,
                CorrectedIntegralError,
                IntegralGain,
                IntegralSlope,
                IntegralIncrement,
                IntegralSum,
            ],
        );
        let pid = [
            (
                "controllerType",
                Value::Enum {
                    class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
                    ordinal: 4,
                },
            ),
            ("Td", Real(1.)),
            ("Nd", Real(2.)),
            ("yd_start", Real(1.)),
        ];
        self.run(
            "CDL.Reals.PID",
            &pid,
            &first,
            Update,
            &[
                DerivativeGain,
                DerivativeTime,
                DerivativeSeedProduct,
                DerivativeSeedOffset,
                DerivativeSeed,
            ],
        );
        self.run(
            "CDL.Reals.PID",
            &pid,
            &[(0., &[Real(0.), Real(0.)]), (1., &[Real(2.), Real(0.)])],
            Emit,
            &[
                DerivativeGain,
                DerivativeTime,
                DerivativeScale,
                DerivativeDifference,
                DerivativeTerm,
            ],
        );
        self.run(
            "CDL.Reals.PIDWithReset",
            &[("y_reset", Real(1.))],
            &[
                (0., &[Real(0.), Real(0.), Boolean(false)]),
                (1., &[Real(0.), Real(0.), Boolean(true)]),
            ],
            Emit,
            &[ResetIntegralTerm],
        );
    }
}

#[test]
fn every_public_expression_has_a_clean_and_a_faulting_active_equation_witness() {
    let mut witnesses = Witnesses::default();
    witnesses.algebra();
    witnesses.sources();
    witnesses.sampling();
    witnesses.dynamics();
    witnesses.timers();
    witnesses.controllers();
    assert_eq!(
        witnesses.0,
        NumericExpression::ALL.iter().map(|e| e.id()).collect()
    );
}
