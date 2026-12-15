//! Rule implementations and deterministic diagnostic ordering for the deep load gate.
//!
//! Every check here is **total and panic-free** on *any* [`ModelGraph`] — including a
//! structurally-malformed, hand-built one whose ids are out of range or whose [`Attrs`] variant
//! violates the R5 tag invariant (a public struct literal can do this, bypassing the checked
//! [`oce_model::Connector::with_attrs`] constructor). Every block/connector/connection index is
//! bounds-checked before use and every `Real`-attribute read goes through
//! [`oce_model::Attrs::as_real`] (which yields `None` on a mismatched tag) rather than an unwrap.
//! A malformed graph yields a [`DiagCode::MalformedDocument`] diagnostic, never an abort
//! (`08` R-ERR-1 / the safety-critical testing standard).

use std::sync::Arc;

use crate::findings::Findings;
use oce_diag::{DiagCode, Diagnostic};
use oce_model::{Attrs, Dir, ModelGraph};

// ---- shared helpers -------------------------------------------------------------------------

use super::{in_degrees, subject_of};

// ---- §7.10 attribute unification (doc 02 §9 R13.1–R13.4) ------------------------------------

/// A `Real` attribute unified by §7.10 (doc 02 §9 R13.1/R13.2 lists exactly these four:
/// `quantity`, `unit`, `min`, `max`).
#[derive(Copy, Clone)]
enum RealAttr {
    Unit,
    Quantity,
    Min,
    Max,
}

impl RealAttr {
    fn label(self) -> &'static str {
        match self {
            RealAttr::Unit => "unit",
            RealAttr::Quantity => "quantity",
            RealAttr::Min => "min",
            RealAttr::Max => "max",
        }
    }

    /// `unit`/`quantity` conflicts are [`DiagCode::UnitQuantityMismatch`]; `min`/`max` (numeric
    /// bounds) are the analogous [`DiagCode::BoundMismatch`].
    fn conflict_code(self) -> DiagCode {
        match self {
            RealAttr::Unit | RealAttr::Quantity => DiagCode::UnitQuantityMismatch,
            RealAttr::Min | RealAttr::Max => DiagCode::BoundMismatch,
        }
    }
}

/// A declared §7.10 attribute value, normalized so one gather-then-decide algorithm handles both
/// the string-valued attributes (`unit`/`quantity`) and the numeric ones (`min`/`max`). Equality is
/// **exact**: text by byte content (no trim/normalize/casefold), `Real` bounds **by bit pattern**
/// (`to_bits`, the crate float-equality convention — never `==`/ε).
#[derive(Clone)]
enum AttrVal {
    Text(Arc<str>),
    Real(f64),
    Int(i64),
}

#[cfg(test)]
thread_local! {
    static AGREEMENT_COMPARISONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl AttrVal {
    fn same(&self, other: &AttrVal) -> bool {
        #[cfg(test)]
        AGREEMENT_COMPARISONS.with(|n| n.set(n.get() + 1));
        match (self, other) {
            (AttrVal::Text(a), AttrVal::Text(b)) => Arc::ptr_eq(a, b) || a.as_ref() == b.as_ref(),
            (AttrVal::Real(a), AttrVal::Real(b)) => a.to_bits() == b.to_bits(),
            (AttrVal::Int(a), AttrVal::Int(b)) => a == b,
            _ => false,
        }
    }

    fn spelling(&self) -> std::borrow::Cow<'_, str> {
        match self {
            AttrVal::Text(s) => s.as_ref().into(),
            AttrVal::Real(x) => format!("{x:?}").into(),
            AttrVal::Int(i) => i.to_string().into(),
        }
    }
}

#[test]
fn erased_fan_out_compares_each_declaration_to_one_witness() {
    use oce_model::{RealAttrs, SignalEndpoint};
    const COUNT: usize = 4096;
    let mut graph = ModelGraph::new();
    graph.signals.push(
        (0..COUNT)
            .map(|i| SignalEndpoint {
                root: None,
                declarations: Vec::new(),
                iri: format!("urn:port:{i:04}").into(),
                connector: None,
                erased: Some(Attrs::Real(RealAttrs {
                    unit: Some("K".into()),
                    ..Default::default()
                })),
            })
            .collect(),
    );
    for conflicting in [false, true] {
        if conflicting {
            graph.signals[0][COUNT - 1].erased = Some(Attrs::Real(RealAttrs {
                unit: Some("degC".into()),
                ..Default::default()
            }));
        }
        AGREEMENT_COMPARISONS.with(|n| n.set(0));
        let result = crate::unify_attributes(&mut graph);
        assert_eq!(result.is_err(), conflicting);
        let comparisons = AGREEMENT_COMPARISONS.with(std::cell::Cell::get);
        assert!((COUNT - 1..=COUNT).contains(&comparisons), "{comparisons}");
    }
}

enum Listing {
    Conflict { nested: bool },
    Display,
}

/// Sort and deduplicate borrowed values first: distinct declarations can have identical
/// excerpts. Render at most four conflict labels. Display warnings retain their exact
/// byte-budget semantics; stop as soon as the list alone cannot possibly fit.
fn displayed_values<T: AsRef<str> + Ord>(mut values: Vec<T>, listing: Listing) -> String {
    values.sort_unstable();
    values.dedup();
    let mut list = String::from("[");
    let limit = match listing {
        Listing::Conflict { .. } => 4,
        Listing::Display => values.len(),
    };
    for (i, value) in values.iter().take(limit).enumerate() {
        if list.len() >= oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES {
            break;
        }
        if i != 0 {
            list.push_str(", ");
        }
        list.push('"');
        let field = oce_diag::reader_text_excerpt(value.as_ref());
        if matches!(listing, Listing::Conflict { nested: true }) {
            // Preserve the nested rule's distinction between lookalikes such as K and K.
            if matches!(field, std::borrow::Cow::Owned(_)) {
                list.extend(field.strip_suffix('…').unwrap_or(&field).escape_default());
                list.push('…');
            } else {
                list.extend(field.escape_default());
            }
        } else {
            let escaped = field.replace('\\', "\\\\").replace('"', "\\\"");
            list.push_str(&oce_diag::visible(&escaped));
        }
        list.push('"');
    }
    if values.len() > limit {
        list.push_str(&format!(", {} more", values.len() - limit));
    }
    list.push(']');
    list
}

/// Read an attribute set's `displayUnit` (R13.3) — `None` if not `Real` or unset.
fn read_display_unit(attrs: &Attrs) -> Option<Arc<str>> {
    attrs.as_real().and_then(|ra| ra.display_unit.clone())
}

#[path = "components.rs"]
mod components;

/// Gather once per active signal and commit only if all signals agree.
pub(crate) fn unify_clusters(model: &mut ModelGraph, diags: &mut Findings) {
    components::gather(model, diags);
}

/// Read a `Real` attribute from an attribute set — `None` if the set is not `Real` (the
/// `as_real()` guard also tolerates a tag-invariant-violating hand-built connector) or it is unset.
fn read_real(attrs: &Attrs, attr: RealAttr) -> Option<AttrVal> {
    let ra = attrs.as_real()?;
    match attr {
        RealAttr::Unit => ra.unit.clone().map(AttrVal::Text),
        RealAttr::Quantity => ra.quantity.clone().map(AttrVal::Text),
        RealAttr::Min => ra.min.map(AttrVal::Real),
        RealAttr::Max => ra.max.map(AttrVal::Real),
    }
}

/// Write a unified `Real` attribute into a matching set, only when its slot is unset.
fn write_real(attrs: &mut Attrs, attr: RealAttr, value: &AttrVal) {
    let Attrs::Real(ra) = attrs else {
        return;
    };
    match (attr, value) {
        (RealAttr::Unit, AttrVal::Text(s)) if ra.unit.is_none() => ra.unit = Some(Arc::clone(s)),
        (RealAttr::Quantity, AttrVal::Text(s)) if ra.quantity.is_none() => {
            ra.quantity = Some(Arc::clone(s));
        }
        (RealAttr::Min, AttrVal::Real(x)) if ra.min.is_none() => ra.min = Some(*x),
        (RealAttr::Max, AttrVal::Real(x)) if ra.max.is_none() => ra.max = Some(*x),
        _ => {}
    }
}
