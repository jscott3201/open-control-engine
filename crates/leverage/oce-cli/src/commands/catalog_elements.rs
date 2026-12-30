//! The `elements` lines of `oce catalog`: how an array, a matrix or a time table is shaped, and what
//! its cells must hold (issue #534).
//!
//! A parameter's `range` (`oce_vocab::parameter_range`) is about values. It says nothing of the
//! rules that tie `k_<i>` to `nin` or refuse a time table whose times decrease. These lines do. They
//! are rendered from the catalog's rules on every run, as a range is, and every rule kind is named in
//! one total `match`, so a new kind does not compile until it is given lines or listed with those that
//! have none.

use oce_api::{
    CatalogPortKind, CatalogRule, PARAM_COL_PLACEHOLDER, PARAM_INDEX_PLACEHOLDER,
    PARAM_ROW_PLACEHOLDER, catalog,
};
use oce_author::MAX_EXACT_INTEGER;

/// The most cells of a matrix or a time table that a load takes. The facade has no constant for it;
/// `tests/catalog_elements.rs` holds the number to the engine at the bound and one past it.
const MOST_CELLS: usize = 1_048_576;

/// One line, and the parameters it is about.
struct Line {
    about: Vec<&'static str>,
    text: String,
}

/// The lines about `parameter`, a CDL name without an index (`k` for `k_<i>`), in the order of the
/// catalog's rules. Empty for a scalar that no array of the class depends on.
pub(super) fn element_lines(class_path: &str, parameter: &str) -> Vec<String> {
    catalog()
        .iter()
        .find(|entry| entry.class_path == class_path)
        .map_or(&[][..], |entry| &entry.param_rules)
        .iter()
        .flat_map(lines)
        .filter(|line| line.about.contains(&parameter))
        .map(|line| line.text)
        .collect()
}

/// What a rule says about the elements of an array.
fn lines(rule: &CatalogRule) -> Vec<Line> {
    match *rule {
        CatalogRule::IntegerArrayElements { base, len }
        | CatalogRule::RealArrayElements { base, len }
        | CatalogRule::BooleanArrayElements { base, len } => vec![length(base, len)],
        CatalogRule::IntegerArrayElementsInRange {
            base,
            len,
            min,
            max,
            ..
        } => vec![
            length(base, len),
            // The array's own `range` has this relation; the other parameter of it is `max`.
            Line {
                about: vec![max],
                text: format!("{min} <= {base}_{PARAM_INDEX_PLACEHOLDER} <= {max}"),
            },
        ],
        CatalogRule::RealMatrixElements { base, .. } => vec![rectangle(base, "")],
        CatalogRule::TimeTableMatrix {
            base,
            values,
            time_scale,
            period,
            extrapolation,
        } => time_table(base, values, time_scale, period, extrapolation),

        // The type, the default and the resolved ports say these.
        CatalogRule::Required { .. }
        | CatalogRule::Boolean { .. }
        | CatalogRule::Real { .. }
        | CatalogRule::EnumMembers { .. }
        | CatalogRule::Structural { .. }
        | CatalogRule::StructuralArrayElements { .. }
        // One offset for each output column; the README says why it has no line.
        | CatalogRule::TimeTableOffset { .. }
        // `range` has these.
        | CatalogRule::RealFinite { .. }
        | CatalogRule::RealGreaterThan { .. }
        | CatalogRule::RealFiniteGreaterThan { .. }
        | CatalogRule::RealGreaterOrEqual { .. }
        | CatalogRule::RealLessOrEqualConstant { .. }
        | CatalogRule::IntegerGreaterOrEqual { .. }
        | CatalogRule::IntegerLessOrEqualConstant { .. }
        | CatalogRule::RealLessOrEqual { .. }
        | CatalogRule::RealTimesIntegerInclusiveRange { .. }
        | CatalogRule::RealQuotientGreaterOrEqual { .. }
        | CatalogRule::IntegerProductLessOrEqualConstant { .. }
        | CatalogRule::RealLessOrEqualWarning { .. }
        | CatalogRule::RealGreaterOrEqualScaledWarning { .. }
        | CatalogRule::RealEqualWarning { .. }
        | CatalogRule::BooleanArrayTrueCountEquals { .. } => Vec::new(),
    }
}

/// Which elements an array of `len` has.
fn length(base: &'static str, len: &'static str) -> Line {
    Line {
        about: vec![base, len],
        text: format!(
            "{base}_{PARAM_INDEX_PLACEHOLDER} has {PARAM_INDEX_PLACEHOLDER} from 1 to {len}"
        ),
    }
}

/// The shape of a matrix that its cells set.
fn rectangle(base: &'static str, columns: &str) -> Line {
    Line {
        about: vec![base],
        text: format!(
            "the largest {PARAM_ROW_PLACEHOLDER} and {PARAM_COL_PLACEHOLDER} given set the shape of \
             {base}, and every cell of it is given{columns}, at most {MOST_CELLS}"
        ),
    }
}

/// The lines of a time table: its shape, its times and its output cells.
fn time_table(
    base: &'static str,
    values: CatalogPortKind,
    time_scale: &'static str,
    period: Option<&'static str>,
    extrapolation: Option<&'static str>,
) -> Vec<Line> {
    let time = format!("{base}_{PARAM_ROW_PLACEHOLDER}_1");
    let on_table = |text: String| Line {
        about: vec![base],
        text,
    };
    let mut lines = vec![
        rectangle(base, ", in at least 2 columns"),
        on_table(format!(
            "{time} is the time and never decreases from row to row"
        )),
    ];
    if let Some(period) = period {
        lines.push(on_table(format!("{base}_1_1 == 0")));
        lines.push(Line {
            about: vec![base, time_scale, period],
            text: format!("the last {time} * {time_scale} < {period}"),
        });
    }
    if let Some(extrapolation) = extrapolation {
        lines.push(Line {
            about: vec![base, extrapolation],
            text: format!(
                "the last {time} > {base}_1_1 if {extrapolation} is Periodic and {base} has more \
                 than one row"
            ),
        });
    }
    let output = match values {
        CatalogPortKind::Real => None,
        CatalogPortKind::Integer => Some("whole numbers"),
        CatalogPortKind::Boolean => Some("0 or 1"),
    };
    if let Some(output) = output {
        lines.push(on_table(format!(
            "the cells of column 2 and up are {output}"
        )));
    }
    if values == CatalogPortKind::Integer {
        lines.push(on_table(format!(
            "the cells of column 2 and up are from -{MAX_EXACT_INTEGER} to {MAX_EXACT_INTEGER}"
        )));
    }
    lines
}
