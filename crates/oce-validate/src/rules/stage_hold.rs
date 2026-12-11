//! The advisory warning for a `CDL.Integers.Stage` whose `holdDuration` is 0 (issue #879).
//!
//! CDL admits the value (the class rule is `holdDuration >= 0`), so this is no refusal and no
//! class rule: a [`oce_blocks::ParamRule`] would move the class signature hash, and with it every
//! blob and content id that holds a `Stage`. It is a warning the parameter pass raises beside
//! the class rules, once per instance, so [`crate::validate`] and
//! [`crate::validate_block_parameters`] report it alike.
//!
//! Why every such instance warns. The source's `when` fires on a rising edge of
//! `time >= pre(tNext) and (checkUpper or not checkLower)`. With no hold the first operand is
//! always true, so the block fires only when the second rises, and that one stays true for good
//! from four states: a start with `u` above `h` or below `-h` (the output keeps `pre_y_start`),
//! the top stage `n` (the two thresholds coincide), and 0 after `u < 0` (the upper threshold is
//! at or below the lower). At `n = 1` both thresholds are always 0, so the first change is the
//! last. No configuration escapes: a run that never reaches one of the four keeps `u` inside
//! `[-h, h]` from its first frame on, or stays between the bottom and top thresholds after it
//! leaves, and which of those an input does is known only at run time. A document's declared
//! bounds on `u` cannot keep its first sample inside `[-h, h]` unless they confine `u` there,
//! and then nothing ever fires and `y` keeps `pre_y_start`. OpenModelica running the pinned
//! `Stage.mo` latches the same way (`oce-conformance`'s `open_modelica_stage.rs` and
//! `open_modelica_stage_off_grid.rs`).
//!
//! The condition is the value as grounded at load equal to zero: `0.0`, `-0.0` (which moves no
//! clock either) or an Integer `0`. A positive hold below half an ulp of the frame time also
//! leaves `tNext` at the firing frame and so behaves like 0, but whether it does depends on the
//! frame clock, which the load does not know; it is not warned. The expiry tolerance of issue
//! #883 (`docs/design/dwell-expiry-tolerance.md`) does not change either case: a hold of 0 takes
//! none, and the tolerance of a positive hold is capped at a quarter of it.
//!
//! How many can warn. Each warning holds its message (315 bytes: the class, then `CONSEQUENCE`)
//! and its subject in the pass's [`oce_diag::DiagnosticList`], whose text is bounded at
//! [`oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES`], so `floor(8 MiB / (315 + subject bytes))` instances
//! warn and one more refuses the model with [`DiagCode::ResourceLimitExceeded`]: 21,788 at
//! 70-byte subjects, the shortest a CXF document reaches the bound with. The count is pinned here
//! with a hand-built model and in `oce-api`'s `stage_zero_hold.rs` through a document, where 21,788
//! such instances pass this pass and are refused by the bound on the model's canonical encoding.

use std::cmp::Ordering;

use crate::findings::Findings;
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockInstance, Value};

use super::block_subject_of;

/// The class this rule reads.
const STAGE_CLASS: &str = "CDL.Integers.Stage";

/// The parameter whose zero value warns.
const HOLD_DURATION: &str = "holdDuration";

/// What the warning says, after naming the class: the consequence, the four latches and the
/// remedy. The example, one frame period, is what steers away from a hold too small to move the
/// frame clock, which behaves like 0 (the module header).
const CONSEQUENCE: &str = "so `y` can latch for good and stop following `u`, as in the source \
     `Stage.mo`: at `pre_y_start` if `u` starts outside [-h, h], at the top stage `n`, or at 0 \
     after `u < 0`; set a hold longer than zero, such as one frame period, to re-arm the block \
     after each change";

/// Raise [`DiagCode::StageZeroHold`] on `blk` when it is a `Stage` whose `holdDuration` is zero.
///
/// Reads only the bound value: an absent, non-numeric or negative `holdDuration` is the class
/// rules' finding, and a non-finite one is refused before any class rule runs. Allocates the
/// message only when it warns. Total and panic-free.
pub(crate) fn check_stage_zero_hold(blk: &BlockInstance, diags: &mut Findings) {
    if blk.class_iri.as_ref() != STAGE_CLASS || !holds_zero(blk) {
        return;
    }
    diags.raise(|| {
        Diagnostic::warning(
            DiagCode::StageZeroHold,
            format!(
                "`{HOLD_DURATION}` on block `{}` is 0, {CONSEQUENCE}",
                blk.class_iri
            ),
        )
        .with_subject(block_subject_of(blk))
    });
}

/// Whether `blk` binds `holdDuration` to a value equal to zero, of either sign. The first
/// binding of the name is the one read, as the block's constructor reads it; a duplicate is the
/// parameter pass's own error.
fn holds_zero(blk: &BlockInstance) -> bool {
    let hold = blk
        .params
        .values
        .iter()
        .find(|(name, _)| name.as_ref() == HOLD_DURATION)
        .map(|(_, value)| value);
    match hold {
        Some(Value::Real(hold)) => matches!(hold.partial_cmp(&0.0), Some(Ordering::Equal)),
        Some(Value::Integer(hold)) => *hold == 0,
        _ => false,
    }
}

#[cfg(test)]
#[path = "stage_hold_tests.rs"]
mod tests;
