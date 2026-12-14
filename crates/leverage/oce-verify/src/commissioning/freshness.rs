//! Output log age on the original model clock. The exact expiry is fresh; its
//! right limit can be stale even if the next log is only one ulp later.

use super::compare_output::Fate;
use super::report::{MAX_STALE_INTERVALS, StaleInterval, TrendFreshness};
use super::window_time::WindowTime;
use crate::verify_error::{VerifyError, VerifyErrorKind};

/// Only expiries that precede a refresh and open a gap inside the window add a cut.
/// Start at the last seed, skipping superseded pre-window history and equal-time rows.
pub(super) fn cuts(
    path: &str,
    logs: &[f64],
    (start, stop): (f64, f64),
    gap: f64,
) -> Result<Vec<f64>, VerifyError> {
    let mut cuts = Vec::new();
    let first = logs.partition_point(|s| *s <= start).saturating_sub(1);
    let logs = &logs[first..logs.partition_point(|s| *s <= stop)];
    for (i, &s) in logs.iter().enumerate() {
        let next = logs.get(i + 1).copied().unwrap_or(stop);
        if logs.get(i + 1) == Some(&s) {
            continue;
        }
        let expiry = s + gap;
        if !expiry.is_finite() || expiry <= s {
            return Err(VerifyError::new(
                VerifyErrorKind::SpecRefused,
                path,
                "maxGap must advance each log to a finite expiry",
            )
            .with_cause("invalid-max-gap"));
        }
        if start <= expiry && expiry < next {
            cuts.push(expiry);
        }
    }
    Ok(cuts)
}

/// Indices into the two original series, one pair per union instant.
pub(super) struct Timeline {
    pub instants: Vec<f64>,
    pub engine: Vec<usize>,
    pub trend: Vec<usize>,
    pub fates: Vec<Fate>,
}

impl Timeline {
    /// Everything that can change mask, coverage or age is already in the union.
    /// An unmasked stale stretch starts either closed (unmask/start after expiry)
    /// or open (expiry). Only a still-stale stop closes its upper endpoint.
    pub(super) fn classify(
        &mut self,
        path: &str,
        logs: &[f64],
        gap: f64,
    ) -> Result<TrendFreshness, VerifyError> {
        let time = WindowTime::new(self.instants[0]);
        let mut result = TrendFreshness::default();
        let mut open = None;
        let mut markers = Vec::new();
        for (i, &t) in self.instants.iter().enumerate() {
            if i > 0 && time.relative(t) <= time.relative(self.instants[i - 1]) {
                return Err(VerifyError::new(
                    VerifyErrorKind::ReplayFailed,
                    path,
                    "distinct trend comparison cuts collapse on the window clock",
                )
                .with_cause("grid-not-increasing"));
            }
            let stop = i + 1 == self.instants.len();
            let expiry = logs[self.trend[i]] + gap;
            let active = self.fates[i] != Fate::Masked;
            let stale = active && t > expiry;
            if stale {
                self.fates[i] = Fate::Uncovered;
                open.get_or_insert((t, true));
            }
            if (!stale || stop)
                && let Some((from, from_inclusive)) = open.take()
            {
                result.intervals_total += 1;
                result.stale_time_s += time.relative(t) - time.relative(from);
                if result.intervals.len() < MAX_STALE_INTERVALS {
                    result.intervals.push(StaleInterval {
                        from,
                        from_inclusive,
                        to: t,
                        to_inclusive: stale,
                    });
                }
            }
            if !stop && active && t == expiry {
                open = Some((t, false));
                if self.fates[i] == Fate::Compared {
                    markers.push(i);
                }
            }
        }
        // Represent the right limit as a gap *at the same coordinate*. This
        // ends the preceding point's duration, breaks geometry and exports a
        // NaN even when no representable interior time exists. Never count it.
        if !markers.is_empty() {
            duplicate(&mut self.instants, &markers);
            duplicate(&mut self.engine, &markers);
            duplicate(&mut self.trend, &markers);
            duplicate(&mut self.fates, &markers);
            for (offset, index) in markers.into_iter().enumerate() {
                self.fates[index + offset + 1] = Fate::Gap;
            }
        }
        Ok(result)
    }
}

/// Linear expansion at sorted indices, without repeated tail shifts.
fn duplicate<T: Copy>(values: &mut Vec<T>, markers: &[usize]) {
    let mut expanded = Vec::with_capacity(values.len() + markers.len());
    let mut next = 0;
    for &i in markers {
        expanded.extend_from_slice(&values[next..=i]);
        expanded.push(values[i]);
        next = i + 1;
    }
    expanded.extend_from_slice(&values[next..]);
    *values = expanded;
}
