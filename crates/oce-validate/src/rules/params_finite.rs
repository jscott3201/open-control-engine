//! The engine-wide Real-parameter finiteness gate (issue #362).
//!
//! Every Real parameter value on every block — whatever its class, and including each element of
//! a Real array parameter, which arrives here already flattened to scalar `base_i` / `base_i_j`
//! entries — must be finite. `NaN`, `+inf` and `-inf` are refused with
//! [`DiagCode::NonFiniteParameter`]. No registered CDL class takes a non-finite parameter (the
//! `Modelica.Constants.inf` alias grounds to `f64::MAX`, which is finite), so there is no per-class
//! opt-out.
//!
//! The predicate itself is [`crate::parameter_value_is_finite`]. A parameter change on a stopped
//! engine passes this same gate, through [`crate::validate_instance_parameters`]. A value that a
//! block works out for a parameter left out can overflow too: [`super::block_params`] refuses it
//! with the same finding, once it knows that the value it is worked out from is not refused. It also
//! refuses, under the same code, a value that overflows where a block runs on it in place of a given
//! one.
//!
//! For CXF loads the resolver refuses earlier and more broadly: strict-finite parameter grounding
//! in `oce-cxf` rejects non-finite values at every composite level and any non-finite expression
//! intermediate, under the same code, so no public load path reaches this gate with a non-finite
//! value today. It is the backstop on the flattened graph: it re-checks every block parameter
//! value, whatever produced it, against any future ingest path or grounding regression.

use crate::findings::Findings;
use oce_blocks::UsedParameterValue;
use oce_diag::quoted_identifier;
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{BlockInstance, Value};

use super::block_subject_of;
use super::number_text::number_text;
use super::params_flattened::{find_param, real_value};

/// Emit one [`DiagCode::NonFiniteParameter`] error per non-finite Real parameter on `blk`, in
/// parameter declaration order, and report whether any was found.
///
/// Runs for every block, including blocks whose class is not registered, so the refusal does not
/// depend on registry coverage. Total and panic-free.
pub(super) fn check_finite_params(blk: &BlockInstance, diags: &mut Findings) -> bool {
    let mut found = false;
    for (name, value) in &blk.params.values {
        // Only a Real can be non-finite; the shared predicate decides which Reals are refused.
        let Value::Real(v) = value else {
            continue;
        };
        if crate::parameter_value_is_finite(value) {
            continue;
        }
        found = true;
        diags.push_about([name.clone()], non_finite(blk, name, *v, ""));
    }
    found
}

/// The error about the value `v` of the parameter `name`, with `note` after it.
pub(super) fn non_finite(blk: &BlockInstance, name: &str, v: f64, note: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::NonFiniteParameter,
        format!(
            "parameter `{name}` on block `{}` must be finite; got {}{note}",
            quoted_identifier(&blk.class_iri),
            number_text(v),
            name = quoted_identifier(name)
        ),
    )
    .with_subject(block_subject_of(blk))
}

/// The error about a block that would run on the value `used`, which is not finite although every given
/// value is. The value to correct is the one of its operand.
pub(super) fn non_finite_used(blk: &BlockInstance, used: &UsedParameterValue) -> Diagnostic {
    let (parameter, operand) = (used.parameter, used.operand);
    let given = find_param(&blk.params, operand).and_then(real_value);
    let given = given.map_or_else(String::new, |given| {
        format!("got {}, with which ", number_text(given))
    });
    Diagnostic::error(
        DiagCode::NonFiniteParameter,
        format!(
            "parameter `{operand}` on block `{}` must leave a finite `{parameter}` to run on; \
             {given}the block would run on `{parameter}` = {}",
            quoted_identifier(&blk.class_iri),
            number_text(used.value),
        ),
    )
    .with_subject(block_subject_of(blk))
}
