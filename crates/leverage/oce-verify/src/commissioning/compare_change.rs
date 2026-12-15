//! One compared output of a reference that gives no `sampling`: the change-of-value comparison
//! (commissioning note, "Comparison" and "As landed: the change-of-value comparison"; issue
//! #746, ruled by the owner on 2026-11-22).
//!
//! Both series are step functions of time ([`super::change_of_value`]): each holds its last
//! sample until the next, the engine's from frame to frame and a trend's from log entry to log
//! entry. The output is compared over the stretches between its instants, never only at them:
//!
//! 1. **The series instants**: `start`, `stop`, and every sample time within the window of the
//!    engine series, the trend series and each of the output's indicators, and every end of an
//!    uncovered stretch. Each series is held at them (the last sample at or before, the last of
//!    an equal-time pair, as on the grid path). With `maxGap`, include expiries and
//!    distinguish the fresh instant from its stale right limit (issue #793).
//!    Masked and uncovered instants and open gaps split the geometry (issue #745).
//! 2. **A Boolean or Integer output** is compared exactly at each series instant, a mismatch an
//!    exceedance of `1`; nothing changes between two instants, so the verdict is exact and
//!    `exceedance_time_s` is the time in mismatch.
//! 3. **A Real output**: each eligible span has its own band around the reference's step
//!    series. Both series close with their held left limits at a gap opening.
//!    `aligned-grid` sweeps whole holds with closed edges and no snap (#792). The instants
//!    take every bound corner inside the span, inheriting the preceding test value. Each
//!    instant's exceedance is the largest error over the stretch to the next instant
//!    ([`super::change_of_value::piece_exceedances`]); the envelope's own errors, at the test's
//!    points, are not read. `exceedance_time_s` is exact for the rounded aligned staircase
//!    even with `ltolx`, and for flat funnel pieces. On sloped funnel pieces it is an upper bound.
//!
//! Aligned and freshness-limited comparisons validate the axis before judging samples. A
//! non-finite engine sample fails the output as on the grid path, before any envelope.
//!
//! **The envelope's time axis** is seconds since the window's start ([`super::window_time`];
//! issue #795): the step series, the funnel, the corner snap ([`snap_radius`]) and the stretches
//! are all on that axis. A reported instant is the recorded one, read by index; a band corner
//! that becomes an instant is reported as `start ⊕ c'`; `exceedance_time_s` sums differences on
//! the axis. A window that starts at zero runs on recorded time, unshifted.

use oce_api::ValueType;

use super::band_export::record;
use super::change_of_value::{
    piece_exceedances, series_instants, snap_radius, snapped, step_series, with_corners,
};
use super::choices::FunnelReference;
use super::compare_output::{
    Comparing, Fate, Sampled, Values, compare_refused, count, empty_output_report, exact, fates_of,
    non_finite_engine, verdict,
};
use super::drive::{Stretch, uncovered_at};
use super::freshness::{Timeline, cuts};
use super::indicator_mask::{IndicatorSeries, active_at};
use super::prepare::{held, held_indexes};
use super::report::{MAX_MASKED_INTERVALS, MaskedInterval, OutputReport, capped};
use super::run_options::{OutputBounds, OutputCurves};
use super::tolerances::PartialTolerances;
use super::window_time::WindowTime;
use crate::eligible::{Bands, spans};
use crate::envelope::{Curve, Envelope, Series};
use crate::verify_error::VerifyError;

/// What one output is compared under when its reference gives no `sampling`.
pub(crate) struct ChangePlan<'a> {
    /// The canonical path.
    pub(crate) path: &'a str,
    /// The output's type.
    pub(crate) value_type: ValueType,
    /// The engine's series: the executed frames.
    pub(crate) engine: Sampled<'a>,
    /// The trend's series.
    pub(crate) trend: Sampled<'a>,
    /// The window's start and stop, model seconds.
    pub(crate) window: (f64, f64),
    /// Optional maximum trend age, in model seconds.
    pub(crate) max_gap: Option<f64>,
    /// Its tolerances after the overrides.
    pub(crate) tolerances: PartialTolerances,
    /// The output's indicators, ANDed.
    pub(crate) indicators: &'a [&'a IndicatorSeries],
    /// The run's uncovered stretches, in time order.
    pub(crate) stretches: &'a [Stretch],
}

/// The ends of `stretches`, ascending: each `from` and each closing `until`.
fn stretch_ends(stretches: &[Stretch]) -> Vec<f64> {
    let mut ends = Vec::with_capacity(stretches.len() * 2);
    for stretch in stretches {
        ends.push(stretch.from);
        ends.extend(stretch.until);
    }
    ends
}

/// Compare one output by change of value and report it.
///
/// # Errors
/// `compare-refused` with the envelope's code as its cause, or `replay-failed`
/// if distinct aligned or freshness-limited series instants collapse on the window axis.
pub(crate) fn compare_change(
    plan: &ChangePlan<'_>,
    comparing: &Comparing,
) -> Result<(OutputReport, OutputCurves), VerifyError> {
    let (start, stop) = plan.window;
    let mut report =
        empty_output_report(plan.path, plan.value_type, plan.tolerances, comparing.role);
    let empty = |report: OutputReport| {
        (
            report,
            OutputCurves {
                output: plan.path.to_owned(),
                errors: Curve::from_columns(Vec::new(), Vec::new()),
                bounds: None,
            },
        )
    };
    let ends = stretch_ends(plan.stretches);
    let mut lists: Vec<&[f64]> = vec![plan.engine.times, plan.trend.times, &ends];
    let expiries;
    if let Some(gap) = plan.max_gap {
        report.freshness = Some(Default::default());
        if ![plan.engine.times, plan.trend.times]
            .iter()
            .all(|times| times.first().is_some_and(|t| *t <= start))
        {
            return Ok(empty(report));
        }
        expiries = cuts(plan.path, plan.trend.times, plan.window, gap)?;
        lists.push(&expiries);
    }
    lists.extend(plan.indicators.iter().map(|series| series.times.as_slice()));
    let (instants, _) = series_instants(start, stop, &lists);
    let (Some(engine), Some(trend)) = (
        held_indexes(plan.engine.times, &instants),
        held_indexes(plan.trend.times, &instants),
    ) else {
        return Ok(empty(report));
    };
    // The trend's sample held at the last instant, `stop`: its last at or before `stop`.
    report.last_sample_t = trend.last().map(|index| plan.trend.times[*index]);
    let fates = fates_of(
        &active_at(plan.indicators, &instants),
        &uncovered_at(plan.stretches, &instants).0,
    );
    // Validate real instants, including expiries, before adding same-time gap markers.
    // Discrete mismatch durations use the same axis as Real comparisons.
    let time = WindowTime::new(start);
    // Unmasked freshness evidence uses durations even during an input outage.
    let needs_axis = if plan.max_gap.is_some() {
        fates.iter().any(|fate| *fate != Fate::Masked)
    } else {
        comparing.envelope == Envelope::AlignedGrid && fates.contains(&Fate::Compared)
    };
    if needs_axis
        && instants
            .windows(2)
            .any(|w| time.relative(w[0]) >= time.relative(w[1]))
    {
        return Err(VerifyError::new(
            crate::VerifyErrorKind::ReplayFailed,
            plan.path,
            "distinct change-of-value instants coincide on the window axis",
        )
        .with_path(plan.path)
        .with_cause("grid-not-increasing"));
    }
    let mut timeline = Timeline {
        instants,
        engine,
        trend,
        fates,
    };
    if let Some(gap) = plan.max_gap {
        report.freshness = Some(timeline.classify(plan.trend.times, gap));
    }
    let Timeline {
        instants,
        engine,
        trend,
        fates,
    } = timeline;
    let axis = time.relative_all(&instants);
    match (plan.engine.values, plan.trend.values) {
        (Values::Real(engine_values), Values::Real(trend_values)) => compare_real(
            plan,
            comparing,
            Held {
                instants: &instants,
                axis: &axis,
                fates,
                engine: held(&engine, engine_values),
                trend: held(&trend, trend_values),
            },
            report,
        ),
        (Values::Discrete(engine_values), Values::Discrete(trend_values)) => {
            let exceedances = exact(
                &fates,
                &held(&engine, engine_values),
                &held(&trend, trend_values),
            );
            Ok(finish(
                plan.path,
                report,
                (&instants, &axis),
                &fates,
                exceedances,
                None,
            ))
        }
        // Bind gives one type to both series.
        _ => Ok(empty(report)),
    }
}

/// Both series of a Real output held at its series instants, with each instant's fate.
struct Held<'a> {
    instants: &'a [f64],
    axis: &'a [f64],
    fates: Vec<Fate>,
    engine: Vec<f64>,
    trend: Vec<f64>,
}

/// The masked stretches of `instants`: each run of masked instants from its first instant to
/// the end of the stretch its last one stands for, the next instant, or the last instant
/// (`stop`) when the run reaches it. So a mask from 5 s to 15 s is `{5, 15}` however few
/// instants lie inside it.
fn masked_stretches(instants: &[f64], fates: &[Fate]) -> Vec<MaskedInterval> {
    let mut intervals = Vec::new();
    let mut open: Option<f64> = None;
    for (k, (t, fate)) in instants.iter().zip(fates).enumerate() {
        if *fate == Fate::Masked {
            open.get_or_insert(*t);
        } else if let Some(from) = open.take() {
            intervals.push(MaskedInterval { from, to: *t });
        }
        if k + 1 == instants.len()
            && let Some(from) = open.take()
        {
            intervals.push(MaskedInterval { from, to: *t });
        }
    }
    intervals
}

/// The report's counts and verdict over `instants` (model seconds), the same instants on the
/// envelope's `axis`, and their `exceedances`, and the curves.
fn finish(
    path: &str,
    mut report: OutputReport,
    (instants, axis): (&[f64], &[f64]),
    fates: &[Fate],
    exceedances: Vec<f64>,
    bounds: Option<OutputBounds>,
) -> (OutputReport, OutputCurves) {
    report.compared = count(fates, Fate::Compared);
    report.masked = count(fates, Fate::Masked);
    report.uncovered = count(fates, Fate::Uncovered);
    let verdict = verdict(instants, axis, fates, &exceedances);
    report.status = verdict.status;
    if report.status == super::report::OutputStatus::Pass
        && report
            .freshness
            .as_ref()
            .is_some_and(|s| s.intervals_total != 0)
    {
        report.status = super::report::OutputStatus::NoData;
    }
    if report.worst.is_none() || report.status != super::report::OutputStatus::Fail {
        report.worst = verdict.worst;
    }
    report.first_exceedance_t = verdict.first;
    report.exceedance_time_s = verdict.exceedance_time_s;
    (report.masked_intervals, report.masked_intervals_total) =
        capped(masked_stretches(instants, fates), MAX_MASKED_INTERVALS);
    let curves = OutputCurves {
        output: path.to_owned(),
        errors: Curve::from_columns(instants.to_vec(), exceedances),
        bounds,
    };
    (report, curves)
}

/// A Real output: the envelope around the reference's step series, the instants with the bound
/// corners, and the largest error over each stretch, all on seconds since the window's start.
fn compare_real(
    plan: &ChangePlan<'_>,
    comparing: &Comparing,
    held: Held<'_>,
    mut report: OutputReport,
) -> Result<(OutputReport, OutputCurves), VerifyError> {
    let Held {
        instants,
        axis,
        fates,
        engine,
        trend,
    } = held;
    let (start, stop) = plan.window;
    let time = WindowTime::new(start);
    if count(&fates, Fate::Compared) == 0 {
        // No envelope is built for an output with nothing compared.
        let errors = vec![f64::NAN; instants.len()];
        return Ok(finish(
            plan.path,
            report,
            (instants, axis),
            &fates,
            errors,
            None,
        ));
    }
    if let Some(errors) = non_finite_engine(instants, &fates, &engine, &mut report) {
        return Ok(finish(
            plan.path,
            report,
            (instants, axis),
            &fates,
            errors,
            None,
        ));
    }
    let (reference, test) = match comparing.role {
        FunnelReference::Engine => (&engine, &trend),
        FunnelReference::Trend => (&trend, &engine),
    };
    let aligned = comparing.envelope == Envelope::AlignedGrid;
    let eligible = |i: usize| fates[i] == Fate::Compared;
    let mut bands = Bands::new(
        comparing.envelope,
        &comparing.limits,
        axis,
        reference,
        eligible,
        true,
    );
    let mut bounds = comparing.bounds.then(OutputBounds::empty);
    let mut pieces = Vec::new();
    let mut origin = Vec::new();
    let mut exceedances = Vec::new();
    let mut next = 0;
    for span in spans(axis.len(), eligible) {
        pieces.extend_from_slice(&axis[next..span.start]);
        origin.extend(next..span.start);
        exceedances.resize(pieces.len(), f64::NAN);
        // Close the last eligible stretch with its own left limit. The gap's
        // first instant is reported once, as ineligible, after this span.
        // An expiry is already the final eligible point, unlike a mask opening
        // where the preceding hold must first be extended to its left limit.
        let closes = span.end < axis.len() && fates[span.end] != Fate::Gap;
        let times = &axis[span.start..span.end + usize::from(closes)];
        let steps = |values: &[f64]| {
            let (mut x, mut y) = step_series(&axis[span.clone()], &values[span.clone()], aligned);
            if closes {
                x.push(axis[span.end]);
                y.push(values[span.end - 1]);
            }
            (x, y)
        };
        let (reference_x, reference_y) = steps(reference);
        let (test_x, test_y) = steps(test);
        if aligned {
            let band = bands
                .aligned_steps(
                    Series::new(&reference_x, &reference_y),
                    Series::new(&test_x, &test_y),
                    &plan.tolerances.resolved(),
                )
                .map_err(|error| compare_refused(plan.path, comparing.envelope, &error))?;
            super::band_export::record_sizes(&mut report, band.width, band.height);
            let keep = band.times.len() - usize::from(closes);
            pieces.extend_from_slice(&band.times[..keep]);
            origin.extend(band.indices[..keep].iter().map(|i| span.start + i));
            exceedances.extend_from_slice(&band.errors[..keep]);
            if let Some(curves) = &mut bounds {
                curves.gap(&axis[next..span.start]);
                curves
                    .reference
                    .append(reference_x.into_iter().zip(reference_y));
                curves.test.append(test_x.into_iter().zip(test_y));
                curves.lower.append(band.lower.points());
                curves.upper.append(band.upper.points());
            }
            next = span.end;
            continue;
        }
        let result = bands
            .compare(
                Series::new(&reference_x, &reference_y),
                Series::new(&test_x, &test_y),
                &plan.tolerances.resolved(),
            )
            .map_err(|error| compare_refused(plan.path, Envelope::Funnel, &error))?;
        record(&mut report, &result);
        // A corner within a few units in the last place of a series instant is read on it, so the
        // funnel's arithmetic never leaves a sliver at exactly one `x` tolerance. The bounds the
        // caller keeps are the envelope's own.
        let radius = snap_radius(start, stop, result.half_width().max);
        let lower = snapped(&result.lower_bound, times, radius);
        let upper = snapped(&result.upper_bound, times, radius);
        let (local, indices) =
            with_corners(times, &lower, &upper, times[0], times[times.len() - 1]);
        let piece_test: Vec<f64> = indices
            .iter()
            .map(|i| test[(span.start + i).min(span.end - 1)])
            .collect();
        let errors = piece_exceedances(&local, &piece_test, &lower, &upper);
        let keep = local.len() - usize::from(closes);
        pieces.extend_from_slice(&local[..keep]);
        origin.extend(indices[..keep].iter().map(|i| span.start + i));
        exceedances.extend_from_slice(&errors[..keep]);
        if let Some(curves) = &mut bounds {
            curves.gap(&axis[next..span.start]);
            curves.span(result, span.len() != axis.len(), Some((&lower, &upper)));
        }
        next = span.end;
    }
    pieces.extend_from_slice(&axis[next..]);
    origin.extend(next..axis.len());
    exceedances.resize(pieces.len(), f64::NAN);
    if let Some(curves) = &mut bounds {
        curves.gap(&axis[next..]);
    }
    let piece_fates: Vec<Fate> = origin.iter().map(|index| fates[*index]).collect();
    // Each piece in model seconds: an instant's own time, or a corner's `start ⊕ c'`.
    let reported = time.reported(&pieces, &origin, instants, axis);
    Ok(finish(
        plan.path,
        report,
        (&reported, &pieces),
        &piece_fates,
        exceedances,
        bounds,
    ))
}

#[cfg(test)]
#[path = "compare_change_tests.rs"]
mod tests;
