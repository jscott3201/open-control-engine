//! The body of a commissioning receipt (commissioning note, "Report and receipt", whose two
//! tables are normative: decision 31).
//!
//! Plain data, built only by [`crate::run_commissioning`] and written by the receipt's one
//! canonical writer. Every field of the note's body and output tables is here, in its type and
//! with its presence rule: a field the table marks "when …" is an `Option`. Each capped list
//! carries its `_total` beside it, and every cap is a constant of this module, never a caller's
//! option (decision 42), so one run has one receipt.

use oce_replay::TimeOrigin;

use super::choices::FunnelReference;
use super::tolerances::PartialTolerances;
use super::trend_types::{MappingRecord, SourceRecord, UnitColumn};
use crate::envelope::HalfSize;
use crate::number::{Literal, Number};
use crate::receipt::{FrameCounts, UnmatchedWarning};

/// The most `units.columns` rows a receipt lists; `units.columns_total` counts them all.
pub const MAX_UNIT_COLUMNS: usize = 256;
/// The most run-time warnings a commissioning receipt lists; `warnings_total` counts them all.
pub const MAX_RUN_WARNINGS: usize = 16;
/// The most findings a receipt lists; `findings_total` counts them all.
pub const MAX_FINDINGS: usize = 64;
/// The most unverified outputs a receipt lists; `unverified_outputs_total` counts them all.
pub const MAX_UNVERIFIED_OUTPUTS: usize = 64;
/// The most masked intervals one output lists; `masked_intervals_total` counts them all.
pub const MAX_MASKED_INTERVALS: usize = 64;
/// Maximum stale intervals shown per output. Totals include every interval.
pub const MAX_STALE_INTERVALS: usize = 64;
/// The most outputs one run compares (decision 42): a complete list, refused past it at bind as
/// `too-many-outputs`.
pub const MAX_COMPARED_OUTPUTS: usize = 4_096;
/// The most comparison points one run holds over all its outputs (decision 42), refused past it
/// at bind as `too-many-points`.
pub const MAX_RUN_POINTS: u64 = 16_777_216;

/// What the caller says the trend files are (decisions 4 and 41): a claim inside the hashed part
/// of the receipt, never checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TrendData {
    /// Recorded by a real controller (`trended`). The default.
    #[default]
    Trended,
    /// Generated, for instance from the engine and perturbed (`synthetic`).
    Synthetic,
}

impl TrendData {
    /// `trended` or `synthetic`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trended => "trended",
            Self::Synthetic => "synthetic",
        }
    }
}

/// A verdict of one output, and of the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputStatus {
    /// At least one instant was compared, none exceeded and no unmasked trend expired.
    Pass,
    /// A compared instant exceeded, or the engine series held a non-finite or out-of-range value
    /// at an instant neither masked nor uncovered.
    Fail,
    /// No eligible failure, but nothing compared or a trend went stale while unmasked.
    NoData,
}

impl OutputStatus {
    /// `pass`, `fail` or `no_data`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NoData => "no_data",
        }
    }
}

/// The type of a compared output: a Real goes through the envelope, the other two are compared
/// exactly (decision 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputType {
    /// `real`.
    Real,
    /// `integer`.
    Integer,
    /// `boolean`.
    Boolean,
}

impl OutputType {
    /// `real`, `integer` or `boolean`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Real => "real",
            Self::Integer => "integer",
            Self::Boolean => "boolean",
        }
    }
}

/// A number as the spec wrote it (a window end, a sampling): written in the receipt as the
/// spec's canonical form writes it, so `5` stays `5` and `5.0` stays `5.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpecNumber(pub(crate) Number);

impl SpecNumber {
    /// The value, in seconds or in its own unit.
    #[must_use]
    pub fn value(&self) -> f64 {
        self.0.seconds()
    }

    /// The spec's canonical spelling of the number.
    #[must_use]
    pub fn canonical(&self) -> String {
        self.0.canonical()
    }
}

/// One parameter edit of the reference: the canonical parameter path and the value as the spec
/// wrote it, in CDL units and never converted (decision 24).
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct CommissioningParam {
    /// The canonical parameter path.
    pub path: String,
    /// The value as the spec wrote it.
    pub value: Literal,
}

/// The body's `time` object.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct TimeRecord {
    /// `time.origin`, when the spec gives one: the instant model seconds count from.
    pub origin: Option<TimeOrigin>,
    /// The window's start, as the spec wrote it.
    pub window_start: SpecNumber,
    /// The window's stop, as the spec wrote it.
    pub window_stop: SpecNumber,
    /// The sampling that applies to the reference, its own or the spec's, as the spec wrote it.
    /// `None` when neither gives one: the outputs are then compared by change of value, each
    /// over the stretches between its own instants (commissioning note, "As landed: the
    /// change-of-value comparison"), and the receipt has no `sampling`.
    pub sampling: Option<SpecNumber>,
    /// Inclusive trend age limit in model seconds, only for references with `maxGap`.
    pub max_gap: Option<SpecNumber>,
}

/// One finding of the spec loader that concerns the top level or this reference.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindingRecord {
    /// The finding's code, `lbl-field-ignored`.
    pub code: String,
    /// The field it is about (`references[1].runController`).
    pub at: String,
}

/// An instant and its exceedance, as reported in `worst`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exceedance {
    /// The instant, in model seconds.
    pub t: f64,
    /// How far the test lay outside the band there, in the output's CDL unit; positive
    /// infinity for a non-finite or out-of-range engine sample.
    pub exceedance: f64,
}

/// A run of masked test instants. With a `sampling`, its first and last instant. Without one
/// each instant stands for the stretch to the next, so the run is its first instant and the end
/// of its last stretch: the instant where the mask ends, or `stop`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskedInterval {
    /// The first masked instant of the run, in model seconds.
    pub from: f64,
    /// With a `sampling`, the last masked instant of the run; without one, where the run's last
    /// stretch ends: the next instant, or `stop`. In model seconds.
    pub to: f64,
}

/// One maximal unmasked interval without a fresh output log, in model seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaleInterval {
    /// Lower endpoint.
    pub from: f64,
    /// Whether the lower endpoint itself is stale and unmasked.
    pub from_inclusive: bool,
    /// Upper endpoint.
    pub to: f64,
    /// Whether the upper endpoint itself is stale and unmasked.
    pub to_inclusive: bool,
}

/// Unmasked stale coverage for one output under `maxGap`, including input outages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrendFreshness {
    /// First 64 intervals, in time order.
    pub intervals: Vec<StaleInterval>,
    /// Number before truncation, including isolated stale instants.
    pub intervals_total: u64,
    /// Sum of all interval lengths in model seconds, before truncation.
    pub stale_time_s: f64,
}

/// One compared output's report (the note's output table).
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct OutputReport {
    /// The canonical path.
    pub output: String,
    /// The output's type.
    pub output_type: OutputType,
    /// The verdict.
    pub status: OutputStatus,
    /// The test instants compared. With a `sampling`, the grid's; without one, the output's
    /// change-of-value instants (the window's ends, every sample time of its two series and its
    /// indicators, every uncovered-stretch end and, for a Real output, every corner of its
    /// band inside the window), each standing for the stretch from it to the next. The corners
    /// depend on the tolerances, so without a `sampling` the count of a Real output does too.
    pub compared: u64,
    /// The test instants an indicator excluded.
    pub masked: u64,
    /// Unmasked test instants in an input outage or beyond the trend's age limit.
    pub uncovered: u64,
    /// Which series the envelope is built around; for a Real output only.
    pub funnel_reference: Option<FunnelReference>,
    /// The tolerances after the overrides; for a Real output only. A name nothing gives is
    /// written `0`.
    pub tolerances: Option<PartialTolerances>,
    /// The half-widths applied, when an envelope was built.
    pub half_width: Option<HalfSize>,
    /// The half-heights applied, when an envelope was built.
    pub half_height: Option<HalfSize>,
    /// The largest exceedance over the compared instants and the earliest instant that has it,
    /// when the status is `fail`. Without a `sampling` the instant is the start of the stretch
    /// whose largest error that is; the error itself may lie at the stretch's end.
    pub worst: Option<Exceedance>,
    /// The earliest compared instant with an exceedance above zero, when the status is `fail`.
    /// Without a `sampling` it is the start of the first stretch with an error above zero: on a
    /// band flat between its corners the test is outside from that instant on, and on a sloped
    /// band the first time outside can be later inside the stretch.
    pub first_exceedance_t: Option<f64>,
    /// The time in exceedance, in seconds: the sum over the compared instants with an exceedance
    /// above zero of the step to the next test instant. Without a `sampling` an instant's
    /// exceedance is the largest error over its stretch, so this is exact for a Boolean or
    /// Integer output and for a Real output whose band is flat between its corners (a staircase,
    /// as a step series' band is without a local `x` tolerance), and an upper bound otherwise; a
    /// step's vertical segment counts no time. The last instant, `stop`, adds nothing but the
    /// test series' value there is still judged against the band read from its left, so an
    /// output whose only excess is the test's at `stop` fails with `0.0` here. A step of the
    /// reference series at exactly `stop` is a vertical whose band spans both levels, so the
    /// reference's new value there is never asserted: the same change passes under the other
    /// `funnel_reference` (the differential's `grid_ramp_at_stop`; the design note, rule 10).
    pub exceedance_time_s: f64,
    /// The runs of masked instants, in time order, each as [`MaskedInterval`] says; at most
    /// [`MAX_MASKED_INTERVALS`].
    pub masked_intervals: Vec<MaskedInterval>,
    /// The number of runs before the cap.
    pub masked_intervals_total: u64,
    /// Empty: masked instants have no band and hence no exceedance (decision 2).
    pub masked_exceedance: Vec<Exceedance>,
    /// Always zero: masked instants have no exceedance.
    pub masked_exceedance_total: u64,
    /// The time of the trend's last sample at or before `stop` that the comparison held, in
    /// model seconds; written only without a `sampling`, even if the log has expired.
    /// A single sample held from before `start`
    /// gives its own time, earlier than `start`. `None` with a `sampling`, and for an output with
    /// no instant at all (`no_data` because a series has no sample at or before `start`); an
    /// output whose every instant is masked or uncovered is `no_data` and still has it.
    pub last_sample_t: Option<f64>,
    /// Present exactly when `maxGap` was supplied. Empty for an unseeded output.
    pub freshness: Option<TrendFreshness>,
}

/// The body of a commissioning receipt (the note's body table, in its order).
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct CommissioningBody {
    /// The run's verdict: `fail` when an output failed; else `no_data` when no output was
    /// compared or one is `no_data`; else `pass`.
    pub status: OutputStatus,
    /// The zero-based index of the reference in the spec's `references`.
    pub reference: u64,
    /// `model`, as the reference writes it; a label.
    pub model: String,
    /// `sequence`, as the reference writes it; a label.
    pub sequence: String,
    /// What the caller says the trends are.
    pub data: TrendData,
    /// The parameter edits, sorted by path bytes; empty when there are none.
    pub parameters: Vec<CommissioningParam>,
    /// `Engine::content_id` after the edits, the id of what ran (decision 30); `None` when there
    /// are no edits. The header's `content_id` is the CXF's as loaded, before them.
    pub content_id: Option<String>,
    /// The time base, origin, window and sampling.
    pub time: TimeRecord,
    /// The mapping file, when the mapping is one.
    pub mapping: Option<MappingRecord>,
    /// The converted points, sorted by `device`; at most [`MAX_UNIT_COLUMNS`].
    pub unit_columns: Vec<UnitColumn>,
    /// The number of converted points before the cap.
    pub unit_columns_total: u64,
    /// One record per trend source, in role then declaration order. Complete.
    pub sources: Vec<SourceRecord>,
    /// The run's frames by status byte; `refused` counts missing-sample refusals only.
    pub frames: FrameCounts,
    /// The CXF's load warnings as `DiagCode` spellings in load order; at most
    /// [`crate::MAX_LOAD_WARNINGS`].
    pub load_warnings: Vec<String>,
    /// The number of load warnings before the cap.
    pub load_warnings_total: u64,
    /// The run-time warnings of the trace in row then emission order; at most
    /// [`MAX_RUN_WARNINGS`].
    pub warnings: Vec<UnmatchedWarning>,
    /// The number of run-time warnings before the cap.
    pub warnings_total: u64,
    /// One report per compared output, sorted by canonical path bytes. Complete.
    pub outputs: Vec<OutputReport>,
    /// The boundary outputs no `expected` source supplies, sorted; at most
    /// [`MAX_UNVERIFIED_OUTPUTS`]. They change no verdict (decision 40).
    pub unverified_outputs: Vec<String>,
    /// The number of unverified outputs before the cap.
    pub unverified_outputs_total: u64,
    /// The spec loader's findings about the top level and this reference; at most
    /// [`MAX_FINDINGS`].
    pub findings: Vec<FindingRecord>,
    /// The number of findings before the cap.
    pub findings_total: u64,
}

/// The first `cap` of `items`, and how many there were.
pub(crate) fn capped<T>(mut items: Vec<T>, cap: usize) -> (Vec<T>, u64) {
    let total = u64::try_from(items.len()).unwrap_or(u64::MAX);
    items.truncate(cap);
    (items, total)
}
