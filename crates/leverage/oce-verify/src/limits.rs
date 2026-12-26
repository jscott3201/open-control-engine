//! The bounds a vector set is read and run under (vectors note, "Bounds"; decision 35; the
//! work-budget note, `docs/design/vector-work-budget.md`, for the four products a run is held to).
//!
//! Three are fixed by the strict profile and shared with the authoring wire form: nesting
//! ([`MAX_DEPTH`]), list length ([`MAX_LIST_LEN`]) and string length ([`MAX_STRING_BYTES`]);
//! three more are fixed by the receipt, caps on a list rather than refusals, past which the
//! receipt keeps the total beside the capped list ([`MAX_LOAD_WARNINGS`],
//! [`MAX_RECORDED_FAILURES`], [`MAX_RECORDED_WARNINGS`]). The rest are [`VerifyLimits`]: each
//! field is a default and a documented maximum at once. A caller may lower any of them, to zero
//! included; a value above the maximum is read as the maximum, so no caller can raise one. Every
//! bound is inclusive: a set *at* a bound loads or runs, one unit past it is refused with its own
//! code, never truncated. So no field of [`VerifyLimits`] changes a receipt's bytes: a lowered
//! limit refuses the run or leaves the receipt as the defaults issue it.

use oce_replay::ReplayLimits;

use crate::compare_limits::CompareLimits;

/// The deepest nesting of objects and arrays. The deepest well-formed set nests six levels (set,
/// scenarios, scenario, inputs, step list, step); two more are allowed so that a misplaced value
/// is reported as a wrong type or an unknown key, not as depth.
pub const MAX_DEPTH: usize = 8;

/// The longest list: scenarios, expectations or one input's steps.
pub const MAX_LIST_LEN: usize = 65_536;

/// The longest string token, in bytes as written between its quotes (an escape counts as the
/// bytes it is written with).
pub const MAX_STRING_BYTES: usize = 4_096;

/// The largest magnitude an integer token may have where the format reads a time (`step_s`,
/// `horizon_s`, a step's `t`, `from_s`, `to_s`, `at_s`): 2^53. A time is a binary64, and up to
/// this magnitude every integer is one exactly, so an integer token never names a time other than
/// the one it spells. A larger time is written as a real (`1e16`), which rounds to the nearest
/// binary64 as every real does.
pub const MAX_TIME_INTEGER: i64 = 1 << 53;

/// The most load-warning codes a receipt lists (`load_warnings`); `load_warnings_total` keeps the
/// count before the cap.
pub const MAX_LOAD_WARNINGS: usize = 64;

/// The most failure records a scenario's receipt lists (`failures`), by tick then by expectation
/// index; `failures_total` keeps the count before the cap. Pinned, not a caller's limit (owner
/// ruling of 2026-11-28, issue #563): every vector receipt is issued at 16, so its `receipt_id`
/// depends on the subject and the set alone. A caller that wants fewer shortens its own copy,
/// outside the receipt.
pub const MAX_RECORDED_FAILURES: usize = 16;

/// The most unmatched run-time warnings a scenario's receipt lists (`warnings`), in row then
/// emission order; `warnings_total` keeps the count before the cap. Pinned like
/// [`MAX_RECORDED_FAILURES`] (issue #563).
pub const MAX_RECORDED_WARNINGS: usize = 16;

/// The bounds on one vector set and its run that the strict profile does not fix.
///
/// `Default` is the documented maxima ([`VerifyLimits::MAX`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifyLimits {
    /// Bytes in the document. Maximum 4 MiB; past it the refusal is `input-too-large`, decided
    /// from the length before a byte is examined.
    pub max_bytes: u64,
    /// Ticks of the set's clock, `horizon_s / step_s + 1`. Maximum 16,777,216; past it the
    /// refusal is `too-many-ticks`, decided from the quotient before any tick is computed.
    pub max_ticks: u64,
    /// Scenarios in the set. Maximum 4,096; past it the refusal is `too-many-scenarios`.
    pub max_scenarios: u32,
    /// Expectations in one scenario. Maximum 4,096; past it the refusal is
    /// `too-many-expectations`.
    pub max_expectations: u32,
    /// Entries in one `params` map, the set's or a scenario's. Maximum 256; past it the refusal
    /// is `too-many-parameters`.
    pub max_parameters: u32,
    /// Mutants the set lists. Maximum 256; past it the refusal is `too-many-mutants`, at load.
    pub max_mutants: u32,
    /// Bytes of every mutant supplied to a run, together. Maximum 64 MiB; past it the refusal is
    /// `too-many-mutant-bytes`, at bind, before any mutant is loaded. Each mutant is also held to
    /// the engine's own CXF byte limit (`oce_api::MAX_CXF_BYTES`), as the subject is.
    pub max_mutant_bytes: u64,
    /// Frames one run may execute, `(N + 1) * scenarios * (2 + mutants)`: the subject runs every
    /// scenario in Reference and in Checked execution, and every mutant is counted as if it ran
    /// every scenario in Reference. Maximum 2^24 = 16,777,216; past it the refusal is
    /// `too-many-frames`, decided at bind's budget step (the work-budget note).
    pub max_total_frames: u64,
    /// Instants one run may compare, `(1 + mutants)` times the sum over the scenarios of the ticks
    /// inside each window plus one per diagnostic expectation. The Checked run compares no
    /// instant, so it is not counted. Maximum 2^28 = 268,435,456; past it
    /// the refusal is `too-many-instants`, decided at bind's budget step.
    pub max_total_instants: u64,
    /// Diagnostic pairing work across all scenarios and scored mutants. Maximum 2^25 units.
    /// One unit per candidate row examined, search enqueue, matched expectation visited to
    /// freeze its ordinal, and assignment (augmenting or freezing). All retries count.
    /// Exhaustion refuses the whole comparison.
    pub max_total_pairing_work: u64,
    /// Equivalent fresh-load work in bytes, `D * (1 + e + s)`: `D` the subject's bytes twice, once
    /// per execution mode, and every supplied mutant's, `e` the distinct non-empty effective edit
    /// lists, `s` the scenarios. Maximum 2^30 = 1,073,741,824; past it the refusal is `too-many-load-bytes`,
    /// decided at bind's budget step, before any load but the subject's first.
    pub max_total_load_bytes: u64,
    /// Byte-frames one run may execute, `(N + 1) * s * D`: each frame weighted by the bytes of
    /// the document that runs it. Maximum 2^40 = 1,099,511,627,776; past it the refusal is
    /// `too-many-frame-bytes`, decided at bind's budget step.
    pub max_total_frame_bytes: u64,
    /// Names in one `when` list. Maximum 16; past it the refusal is `too-many-when-signals`, at
    /// load. A mask costs its names times its window's ticks, so this bounds that product.
    pub max_when_signals: u32,
    /// The limits every tolerance window's two envelope comparisons run under
    /// ([`CompareLimits`]): the two point caps, checked at bind's budget step (a `within` window
    /// with more ticks than the cap of the set's envelope is `too-many-points`), and the
    /// loop-removal work bound, which a comparison that passes it refuses as `compare-refused`
    /// with the cause `work-limit-exceeded`. Each field is lowered to its documented maximum,
    /// never raised.
    pub compare: CompareLimits,
    /// Work the `aligned-grid` comparisons of one run may ask for: `(1 + mutants)` times the sum,
    /// over the tolerance windows of a set whose envelope is `aligned-grid`, of each window's
    /// ticks squared, since that envelope tests every grid point against every rectangle.
    /// Maximum 2^32 = 4,294,967,296 (four windows at the aligned-grid point cap of 32,768
    /// ticks, or fourteen days at 5 s); past it the refusal is `too-many-points`, at bind's
    /// budget step, before any comparison work (owner ruling of 2026-11-21). The worst case,
    /// measured in a release build on arm64, end to end at exactly 2^32 units: any nonzero `x`
    /// tolerance gives each rectangle three grid points, tripling the grid, so a window's two
    /// comparisons cost about 2.25 ns per unit; 4,096 windows of 1,024 ticks with `atolx` 0.3
    /// took 9.7 s and four windows of 32,768 ticks 7.2 s, against 3.1 s and 2.4 s with a `y`
    /// tolerance only. So the largest admitted run takes about ten seconds.
    pub max_total_aligned_grid_work: u64,
    /// The limits each scenario's replay runs under ([`oce_replay::ReplayLimits`]); each field is
    /// lowered to that crate's documented maximum, never raised. A scenario's Reference and Checked
    /// traces are in memory together and share one `max_trace_bytes`. A scenario whose `N + 1` ticks
    /// pass its `max_frames` is `too-many-frames` at bind; a replay stopped by another of them is
    /// `replay-failed`.
    pub replay: ReplayLimits,
}

impl VerifyLimits {
    /// The documented maxima, which are also the defaults.
    pub const MAX: Self = Self {
        max_bytes: 4 * 1024 * 1024,
        max_ticks: 16_777_216,
        max_scenarios: 4_096,
        max_expectations: 4_096,
        max_parameters: 256,
        max_mutants: 256,
        max_mutant_bytes: 64 * 1024 * 1024,
        max_total_frames: 1 << 24,
        max_total_instants: 1 << 28,
        max_total_pairing_work: 1 << 25,
        max_total_load_bytes: 1 << 30,
        max_total_frame_bytes: 1 << 40,
        max_when_signals: 16,
        compare: CompareLimits::MAX,
        max_total_aligned_grid_work: 1 << 32,
        replay: ReplayLimits::MAX,
    };

    /// These limits with every field above its documented maximum lowered to that maximum: the
    /// limits a load actually applies.
    #[must_use]
    pub fn effective(&self) -> Self {
        let max = Self::MAX;
        Self {
            max_bytes: self.max_bytes.min(max.max_bytes),
            max_ticks: self.max_ticks.min(max.max_ticks),
            max_scenarios: self.max_scenarios.min(max.max_scenarios),
            max_expectations: self.max_expectations.min(max.max_expectations),
            max_parameters: self.max_parameters.min(max.max_parameters),
            max_mutants: self.max_mutants.min(max.max_mutants),
            max_mutant_bytes: self.max_mutant_bytes.min(max.max_mutant_bytes),
            max_total_frames: self.max_total_frames.min(max.max_total_frames),
            max_total_instants: self.max_total_instants.min(max.max_total_instants),
            max_total_pairing_work: self.max_total_pairing_work.min(max.max_total_pairing_work),
            max_total_load_bytes: self.max_total_load_bytes.min(max.max_total_load_bytes),
            max_total_frame_bytes: self.max_total_frame_bytes.min(max.max_total_frame_bytes),
            max_when_signals: self.max_when_signals.min(max.max_when_signals),
            compare: self.compare.effective(),
            max_total_aligned_grid_work: self
                .max_total_aligned_grid_work
                .min(max.max_total_aligned_grid_work),
            replay: lowered(&self.replay),
        }
    }
}

/// `limits` with every field above [`ReplayLimits::MAX`] lowered to it, so the limits a scenario
/// replays under always pass `ReplayLimits::validate`.
pub(crate) fn lowered(limits: &ReplayLimits) -> ReplayLimits {
    let max = ReplayLimits::MAX;
    ReplayLimits {
        max_rows: limits.max_rows.min(max.max_rows),
        max_columns: limits.max_columns.min(max.max_columns),
        max_cell_bytes: limits.max_cell_bytes.min(max.max_cell_bytes),
        max_source_bytes: limits.max_source_bytes.min(max.max_source_bytes),
        max_steps: limits.max_steps.min(max.max_steps),
        max_frames: limits.max_frames.min(max.max_frames),
        max_trace_bytes: limits.max_trace_bytes.min(max.max_trace_bytes),
    }
}

impl Default for VerifyLimits {
    fn default() -> Self {
        Self::MAX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_documented_maxima() {
        let limits = VerifyLimits::default();
        assert_eq!(limits, VerifyLimits::MAX);
        assert_eq!(limits.max_bytes, 4_194_304);
        assert_eq!(limits.max_ticks, 16_777_216);
        assert_eq!(limits.max_scenarios, 4_096);
        assert_eq!(limits.max_expectations, 4_096);
        assert_eq!(limits.max_parameters, 256);
        assert_eq!(limits.max_mutants, 256);
        assert_eq!(limits.max_mutant_bytes, 67_108_864);
        assert_eq!(limits.max_total_frames, 16_777_216);
        assert_eq!(limits.max_total_instants, 268_435_456);
        assert_eq!(limits.max_total_pairing_work, 33_554_432);
        assert_eq!(limits.max_total_load_bytes, 1_073_741_824);
        assert_eq!(limits.max_total_frame_bytes, 1_099_511_627_776);
        assert_eq!(limits.max_when_signals, 16);
        assert_eq!(limits.compare, CompareLimits::MAX);
        assert_eq!(limits.max_total_aligned_grid_work, 4_294_967_296);
        assert_eq!(limits.replay, ReplayLimits::MAX);
        assert_eq!(MAX_LOAD_WARNINGS, 64);
        assert_eq!((MAX_RECORDED_FAILURES, MAX_RECORDED_WARNINGS), (16, 16));
        assert_eq!(MAX_DEPTH, 8);
        assert_eq!(MAX_LIST_LEN, 65_536);
        assert_eq!(MAX_STRING_BYTES, 4_096);
        assert_eq!(MAX_TIME_INTEGER, 9_007_199_254_740_992);
    }

    #[test]
    fn a_limit_can_be_lowered_and_never_raised() {
        let lowered = VerifyLimits {
            max_bytes: 10,
            max_ticks: 0,
            max_scenarios: 1,
            max_expectations: 2,
            max_parameters: 3,
            max_mutants: 4,
            max_mutant_bytes: 6,
            max_total_frames: 5,
            max_total_instants: 8,
            max_total_pairing_work: 7,
            max_total_load_bytes: 9,
            max_total_frame_bytes: 0,
            max_when_signals: 2,
            compare: CompareLimits {
                max_funnel_points: 3,
                max_aligned_grid_points: 0,
                max_loop_removal_work: 4,
            },
            max_total_aligned_grid_work: 11,
            replay: ReplayLimits {
                max_rows: 7,
                max_columns: 0,
                max_cell_bytes: 1,
                max_source_bytes: 2,
                max_steps: 3,
                max_frames: 4,
                max_trace_bytes: 5,
            },
        };
        assert_eq!(lowered.effective(), lowered);
        let raised = VerifyLimits {
            max_bytes: u64::MAX,
            max_ticks: u64::MAX,
            max_scenarios: u32::MAX,
            max_expectations: u32::MAX,
            max_parameters: u32::MAX,
            max_mutants: u32::MAX,
            max_mutant_bytes: u64::MAX,
            max_total_frames: u64::MAX,
            max_total_instants: u64::MAX,
            max_total_pairing_work: u64::MAX,
            max_total_load_bytes: u64::MAX,
            max_total_frame_bytes: u64::MAX,
            max_when_signals: u32::MAX,
            compare: CompareLimits {
                max_funnel_points: usize::MAX,
                max_aligned_grid_points: usize::MAX,
                max_loop_removal_work: u64::MAX,
            },
            max_total_aligned_grid_work: u64::MAX,
            replay: ReplayLimits {
                max_rows: u64::MAX,
                max_columns: u32::MAX,
                max_cell_bytes: u32::MAX,
                max_source_bytes: u64::MAX,
                max_steps: u64::MAX,
                max_frames: u64::MAX,
                max_trace_bytes: u64::MAX,
            },
        };
        assert_eq!(raised.effective(), VerifyLimits::MAX);
        assert!(raised.effective().replay.validate().is_ok());
        // One past each maximum is still the maximum.
        let max = VerifyLimits::MAX;
        let one_past = VerifyLimits {
            max_bytes: max.max_bytes + 1,
            max_ticks: max.max_ticks + 1,
            max_scenarios: max.max_scenarios + 1,
            max_expectations: max.max_expectations + 1,
            max_parameters: max.max_parameters + 1,
            max_mutants: max.max_mutants + 1,
            max_mutant_bytes: max.max_mutant_bytes + 1,
            max_total_frames: max.max_total_frames + 1,
            max_total_instants: max.max_total_instants + 1,
            max_total_pairing_work: max.max_total_pairing_work + 1,
            max_total_load_bytes: max.max_total_load_bytes + 1,
            max_total_frame_bytes: max.max_total_frame_bytes + 1,
            max_when_signals: max.max_when_signals + 1,
            compare: CompareLimits {
                max_funnel_points: max.compare.max_funnel_points + 1,
                max_aligned_grid_points: max.compare.max_aligned_grid_points + 1,
                max_loop_removal_work: max.compare.max_loop_removal_work + 1,
            },
            max_total_aligned_grid_work: max.max_total_aligned_grid_work + 1,
            replay: ReplayLimits {
                max_rows: max.replay.max_rows + 1,
                max_columns: max.replay.max_columns + 1,
                max_cell_bytes: max.replay.max_cell_bytes + 1,
                max_source_bytes: max.replay.max_source_bytes + 1,
                max_steps: max.replay.max_steps + 1,
                max_frames: max.replay.max_frames + 1,
                max_trace_bytes: max.replay.max_trace_bytes + 1,
            },
        };
        assert_eq!(one_past.effective(), VerifyLimits::MAX);
    }
}
