//! A parameter's range: the bounds and relations that a load enforces on its value.
//!
//! The vocabulary never stores a bound (design note decision 8): the engine's rules are what an
//! author is judged against, so the text is rendered from them every time a view is built. A
//! **range** here is every bound that a rule places on a parameter's *value*, every relation to another
//! parameter, a relation whose violation only warns included, and every bound on the elements of an
//! array parameter. It is not every check: see "Checks without a line" at [`parameter_range`].
//!
//! The engine has its rules in two lists. Those of the catalog
//! (`oce_api::CatalogEntry::param_rules`) are part of the catalog tag. The limits beside them
//! (`oce_api::parameter_limits()`, issue #1399) are not, and a line about one says so
//! ([`NOT_IN_CATALOG_TAG`]). [`parameter_range`] reads both for a class, so no caller can show one
//! list and forget the other.
//!
//! Rules about what kind of value a parameter takes, how an array is shaped, what the cells of a time
//! table hold or that a parameter drives the port structure render nothing. Every [`CatalogRule`] is
//! named in one total `match`, so a new rule kind does not compile until it is given a rendering
//! or listed with those.

use oce_api::{CatalogRule, PARAM_INDEX_PLACEHOLDER, WorkedOutLimit, catalog, parameter_limits};

/// How a line of [`parameter_range`] ends that comes from `oce_api::parameter_limits()` and not
/// from a rule of the catalog, after one space: a load enforces it all the same, but the catalog
/// tag does not cover it.
pub const NOT_IN_CATALOG_TAG: &str = "(not part of the catalog tag)";

/// The bounds and relations that a load enforces on the value of `parameter`, one line of plain text
/// for each: the catalog's rules, then the limits beside them, each in declaration order.
///
/// `class_path` is a class as the catalog spells it; `parameter` is the CDL name
/// (`uLow`; `k` for the catalog's array template `k_<i>`, see
/// [`crate::parameter_base_name`]). A rule that relates two parameters is listed for both
/// (`uLow <= uHigh`), and one that holds in some modes of a block for the mode as well
/// (`Td / Nd >= 1e-13 if controllerType is PD or PID`). A relation the engine only warns about ends in `warns`
/// (`uLow == uHigh warns`); the authoring validator reports every such warning as an error (it
/// keeps only `stage-zero-hold`, a warning no rule here raises, as advice; issue #879).
/// Real bounds are spelled as Rust prints the `f64` (`1e-13`, `0.0`), which reads back to the
/// same bits.
///
/// A line about a limit beside the catalog's rules ends in [`NOT_IN_CATALOG_TAG`]:
/// `h >= 0.0 (not part of the catalog tag)`. Where a load also holds the value that the class
/// works out for a parameter that is left out, a line says so for that parameter and for the one
/// it is worked out from: `minTruFalHol left out is checked as 0.01 * period`, and the same end.
///
/// Empty when no bound and no relation constrains the value, and for a class or a parameter that the
/// catalog does not have. Pure. Never panics: [`parameter_limits`] would panic only for a broken table
/// of the engine, and a test of `oce-api` reads every row of the one it has.
///
/// # Checks without a line
///
/// A load can refuse a value although no line speaks of it. These checks give none:
///
/// - its type: a value that cannot be read or is of another type, an unknown enumeration member, an
///   Integer above 2^53 in magnitude on a Real parameter;
/// - a value that is not finite, given, worked out or used in place of a given one, except where a
///   rule of the class says so (`pAtm > 0.0 and finite`);
/// - the shape of an array or a matrix: an element outside its length, a cell left out, too many
///   cells, or a time table of one column;
/// - the cells of a time table: times that decrease or do not fit `timeScale`, `period` or
///   `extrapolation`; in an Integer or Boolean table also a first time other than 0, and an output cell
///   that is no Integer, or no 0 or 1;
/// - the start in Checked execution, which is the default: a `MultiMax` or `MultiMin` with `nin` 0, and
///   values from which a block works out a start state that is not finite;
/// - the size of the whole model, which a large array or table can exceed.
///
/// The warning `stage-zero-hold`, about a `holdDuration` of 0, gives no line either.
///
/// ```
/// use oce_vocab::parameter_range;
///
/// assert_eq!(parameter_range("CDL.Reals.PID", "Ti"), ["Ti >= 1e-13"]);
/// assert_eq!(
///     parameter_range("CDL.Reals.Greater", "h"),
///     ["h >= 0.0 (not part of the catalog tag)"]
/// );
/// ```
#[must_use]
pub fn parameter_range(class_path: &str, parameter: &str) -> Vec<String> {
    let entry = catalog()
        .iter()
        .find(|entry| entry.class_path == class_path);
    let row = parameter_limits()
        .iter()
        .find(|row| row.class_path == class_path);
    range_lines(
        entry.map_or(&[], |entry| &entry.param_rules),
        row.map_or(&[], |row| &row.rules),
        row.map_or(&[], |row| &row.worked_out),
        parameter,
    )
}

/// The lines about `parameter`: those of the catalog's `rules`, then those of `limits` and
/// `worked_out`, which are marked.
fn range_lines(
    rules: &[CatalogRule],
    limits: &[CatalogRule],
    worked_out: &[WorkedOutLimit],
    parameter: &str,
) -> Vec<String> {
    let beside = limits
        .iter()
        .filter_map(constraint)
        .chain(worked_out.iter().map(worked_out_constraint))
        .map(|constraint| Constraint {
            text: format!("{} {NOT_IN_CATALOG_TAG}", constraint.text),
            ..constraint
        });
    rules
        .iter()
        .filter_map(constraint)
        .chain(beside)
        .filter(|constraint| constraint.about.contains(&parameter))
        .map(|constraint| constraint.text)
        .collect()
}

/// One rule as a value constraint: the parameters it constrains and its text.
struct Constraint {
    about: Vec<&'static str>,
    text: String,
}

fn on(name: &'static str, text: String) -> Option<Constraint> {
    Some(Constraint {
        about: vec![name],
        text,
    })
}

fn between(left: &'static str, right: &'static str, text: String) -> Option<Constraint> {
    Some(Constraint {
        about: vec![left, right],
        text,
    })
}

/// What a load does with the value that a class works out for a parameter that is left out: it
/// holds the value to the lines about that parameter.
fn worked_out_constraint(limit: &WorkedOutLimit) -> Constraint {
    Constraint {
        about: vec![limit.parameter, limit.operand],
        text: format!(
            "{} left out is checked as {}",
            limit.parameter, limit.formula
        ),
    }
}

/// The value constraint a rule states, or `None` for a rule about type, shape or structure.
fn constraint(rule: &CatalogRule) -> Option<Constraint> {
    match *rule {
        // What kind of value the parameter takes: its type and default say so.
        CatalogRule::Required { .. }
        | CatalogRule::Boolean { .. }
        | CatalogRule::Real { .. }
        | CatalogRule::EnumMembers { .. }
        // Which parameters drive the ports: the resolved ports show it.
        | CatalogRule::Structural { .. }
        | CatalogRule::StructuralArrayElements { .. }
        // How an array is typed and shaped: the template name and the length parameter say so.
        | CatalogRule::IntegerArrayElements { .. }
        | CatalogRule::RealArrayElements { .. }
        | CatalogRule::BooleanArrayElements { .. }
        | CatalogRule::RealMatrixElements { .. }
        | CatalogRule::TimeTableMatrix { .. }
        | CatalogRule::TimeTableOffset { .. } => None,

        CatalogRule::RealFinite { name } => on(name, format!("{name} is finite")),
        CatalogRule::RealGreaterThan { name, min } => on(name, format!("{name} > {min:?}")),
        CatalogRule::RealFiniteGreaterThan { name, min } => {
            on(name, format!("{name} > {min:?} and finite"))
        }
        CatalogRule::RealGreaterOrEqual { name, min } => on(name, format!("{name} >= {min:?}")),
        CatalogRule::RealLessOrEqualConstant { name, max } => {
            on(name, format!("{name} <= {max:?}"))
        }
        CatalogRule::IntegerGreaterOrEqual { name, min } => on(name, format!("{name} >= {min}")),
        CatalogRule::IntegerLessOrEqualConstant { name, max } => {
            on(name, format!("{name} <= {max}"))
        }

        CatalogRule::RealLessOrEqual { lower, upper } => {
            between(lower, upper, format!("{lower} <= {upper}"))
        }
        CatalogRule::RealTimesIntegerInclusiveRange {
            real,
            integer,
            min,
            max,
        } => between(
            real,
            integer,
            format!("{min:?} <= {real} * {integer} <= {max:?}"),
        ),
        // Listed for the mode too: choosing one of its members can refuse the two others.
        CatalogRule::RealQuotientGreaterOrEqual {
            dividend,
            divisor,
            min,
            mode,
            members,
        } => Some(Constraint {
            about: vec![dividend, divisor, mode],
            text: format!(
                "{dividend} / {divisor} >= {min:?} if {mode} is {}",
                members.join(" or ")
            ),
        }),
        CatalogRule::IntegerProductLessOrEqualConstant { left, right, max } => {
            between(left, right, format!("{left} * {right} <= {max}"))
        }

        // The rule holds when the relation does; the text names the case that warns.
        CatalogRule::RealLessOrEqualWarning { lower, upper } => {
            between(lower, upper, format!("{lower} > {upper} warns"))
        }
        CatalogRule::RealGreaterOrEqualScaledWarning {
            left,
            right,
            factor,
        } => between(left, right, format!("{left} < {factor:?} * {right} warns")),
        CatalogRule::RealEqualWarning { left, right } => {
            between(left, right, format!("{left} == {right} warns"))
        }

        CatalogRule::IntegerArrayElementsInRange { base, min, max, .. } => on(
            base,
            format!("{min} <= {base}_{PARAM_INDEX_PLACEHOLDER} <= {max}"),
        ),
        CatalogRule::BooleanArrayTrueCountEquals { base, count, .. } => between(
            base,
            count,
            format!("the number of true {base}_{PARAM_INDEX_PLACEHOLDER} == {count}"),
        ),
    }
}

#[cfg(test)]
#[path = "range_tests.rs"]
mod tests;
