//! The limits that a load enforces beside the catalog's rules (issue #1399).
//!
//! A class's rules are part of its catalog entry, so they are in the catalog JSON, in the catalog
//! tag and in the content id of every document that uses the class. A limit that only refuses more
//! values is in a table of its own in the engine and moves none of these. The rows of that table
//! are here, in the form of the catalog's rules, so that a tool can show an author both.

use std::sync::OnceLock;

use oce_blocks::{DefaultSource, PARAM_LIMITS, ParamLimits, class_parameters};

use crate::CatalogRule;
use crate::catalog_adapter::RuleAdapter;

/// The limits of one class that are not in its [`crate::CatalogEntry::param_rules`].
///
/// ```compile_fail,E0639
/// use oce_api::ParameterLimits;
/// fn rebuild(row: ParameterLimits) { let _ = ParameterLimits { ..row }; }
/// ```
///
/// ```
/// use oce_api::ParameterLimits;
/// fn inspect(row: ParameterLimits) { let ParameterLimits { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterLimits {
    /// Canonical registered class identity, as in [`crate::CatalogEntry::class_path`].
    pub class_path: &'static str,
    /// Further rules about the values that a model gives, judged as the catalog's rules are.
    pub rules: Vec<CatalogRule>,
    /// The values that the class works out for a parameter that is left out, and that a load then
    /// holds to the rules about that parameter, those of the catalog and those of [`Self::rules`].
    /// A worked-out value that is not here is held to no rule, except that it is finite.
    pub worked_out: Vec<WorkedOutLimit>,
}

/// One parameter whose worked-out value a load holds to the parameter's rules.
///
/// ```compile_fail,E0639
/// use oce_api::WorkedOutLimit;
/// fn rebuild(row: WorkedOutLimit) { let _ = WorkedOutLimit { ..row }; }
/// ```
///
/// ```
/// use oce_api::WorkedOutLimit;
/// fn inspect(row: WorkedOutLimit) { let WorkedOutLimit { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkedOutLimit {
    /// The parameter that a model can leave out.
    pub parameter: &'static str,
    /// The parameter that its value is then worked out from, and so the one to correct.
    pub operand: &'static str,
    /// How the class works the value out: the formula of [`crate::CatalogDefault::Derived`].
    pub formula: &'static str,
}

/// The limits of single classes that a load and a parameter change enforce beside the catalog's
/// rules, at most one row for each class.
///
/// **These limits are not part of the catalog.** [`crate::catalog()`], [`crate::CATALOG_JSON`] and
/// the tag of [`crate::catalog_content_id`] do not hold them, so a row can be added without moving
/// the tag, a content id or a class signature. Two engines with one catalog tag can therefore
/// differ in the values that they refuse; compare this list too where that matters. A class
/// without a row has no such limit. [`crate::ParamAttrs`] has the lower and upper
/// bounds that either list puts on one parameter alone. It has no rule about several parameters, such
/// as [`crate::CatalogRule::RealQuotientGreaterOrEqual`].
///
/// Some checks of a load are in neither list: that a value is finite, given, worked out or used in
/// place of a given one ([`crate::ReplacedValue`]), that an Integer on a Real parameter is exact, the
/// size of the whole model, and the start of a run in Checked execution.
///
/// The first call allocates the rows once. It reads no engine and is never called by a tick.
///
/// ```
/// use oce_api::{CatalogRule, parameter_limits};
///
/// let row = parameter_limits()
///     .iter()
///     .find(|row| row.class_path == "CDL.Reals.GreaterThreshold")
///     .expect("a comparison block has a limit");
/// assert_eq!(row.rules, [CatalogRule::RealGreaterOrEqual { name: "h", min: 0.0 }]);
/// ```
///
/// # Panics
///
/// Never with the table that the engine has. A row that names a parameter which its class does not work
/// out would panic at the first call, and a test of this crate reads every row.
#[must_use]
pub fn parameter_limits() -> &'static [ParameterLimits] {
    static LIMITS: OnceLock<Vec<ParameterLimits>> = OnceLock::new();
    LIMITS.get_or_init(|| PARAM_LIMITS.iter().map(project_row).collect())
}

fn project_row(row: &ParamLimits) -> ParameterLimits {
    let worked_out = |parameter: &&'static str| {
        worked_out_limit(row.class_path, parameter).unwrap_or_else(|| {
            panic!(
                "{} does not work out `{parameter}` from another parameter",
                row.class_path
            )
        })
    };
    ParameterLimits {
        class_path: row.class_path,
        rules: row
            .rules
            .iter()
            .map(|rule| rule.project::<RuleAdapter>())
            .collect(),
        worked_out: row.judged_when_left_out.iter().map(worked_out).collect(),
    }
}

fn worked_out_limit(class_path: &str, parameter: &'static str) -> Option<WorkedOutLimit> {
    let declared = class_parameters(class_path)?
        .into_iter()
        .find(|declared| declared.name == parameter)?;
    let DefaultSource::Derived { formula } = declared.default else {
        return None;
    };
    Some(WorkedOutLimit {
        parameter,
        operand: oce_blocks::derived_parameter_operand(class_path, parameter)?,
        formula,
    })
}

#[cfg(test)]
#[path = "parameter_limits_tests.rs"]
mod tests;
