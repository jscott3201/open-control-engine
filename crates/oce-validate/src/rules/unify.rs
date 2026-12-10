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

use std::collections::HashMap;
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

/// An `Integer` bound unified by §7.10 (Integer carries no unit/quantity, §3.1 matrix — only
/// `min`/`max`).
#[derive(Copy, Clone)]
enum IntAttr {
    Min,
    Max,
}

#[derive(Clone, Copy)]
struct ClusterMembers<'a> {
    connectors: &'a [u32],
    boundary_outputs: &'a [usize],
}

#[derive(Default)]
struct ClusterEntries {
    connectors: Vec<u32>,
    boundary_outputs: Vec<usize>,
}

impl IntAttr {
    fn label(self) -> &'static str {
        match self {
            IntAttr::Min => "min",
            IntAttr::Max => "max",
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

impl AttrVal {
    fn same(&self, other: &AttrVal) -> bool {
        match (self, other) {
            (AttrVal::Text(a), AttrVal::Text(b)) => a.as_ref() == b.as_ref(),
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

/// Sort and deduplicate full values first: distinct declarations can have identical excerpts.
fn displayed_values<T: AsRef<str> + Ord>(mut values: Vec<T>) -> String {
    values.sort_unstable();
    values.dedup();
    let mut list = String::from("[");
    for (i, value) in values.iter().enumerate() {
        if i != 0 {
            list.push_str(", ");
        }
        list.push('"');
        let field = oce_diag::reader_text_excerpt(value.as_ref());
        // Quote literal delimiters before visible() adds its own backslash escapes.
        let escaped = field.replace('\\', "\\\\").replace('"', "\\\"");
        list.push_str(&oce_diag::visible(&escaped));
        list.push('"');
    }
    list.push(']');
    list
}

/// Read an attribute set's `displayUnit` (R13.3) — `None` if not `Real` or unset.
fn read_display_unit(attrs: &Attrs) -> Option<Arc<str>> {
    attrs.as_real().and_then(|ra| ra.display_unit.clone())
}

/// §7.10 attribute unification (doc 02 §9 R13.1–R13.4), as a **gather-then-decide cluster
/// algorithm** — always **deterministic**, and **order-independent for every structurally-valid
/// graph**.
///
/// Under single assignment every `In` connector has in-degree ≤ 1, and in a *structurally-valid*
/// graph an `In` connector is never a connection *source* (using one as a `from` is a
/// [`super::structural::check_connections`] `DirectionMismatch` that fails the load). So a connected
/// component is a disjoint **star**: one output connector, the inputs it drives, and any declared
/// boundary outputs that alias its value. Structurally valid aliases reference an `Out` connector
/// with a matching attribute variant; malformed aliases are excluded here and refused by
/// [`super::structural::check_boundary_outputs`]. No member then belongs to two clusters, so the
/// result is genuinely order-independent. (We cluster only inputs whose in-degree is exactly 1; a
/// multiply-driven input is a [`super::structural::check_single_assignment`] error, excluded so a
/// cluster never double-*writes* a connector.) For each star, each `Real` attribute in
/// `{unit, quantity, min, max}` and each `Integer` bound in `{min, max}` is *gathered* (the set of
/// declared, non-default values across all members) then *decided*:
/// - **R13.1** ≥ 2 distinct values → a `shall`-error ([`DiagCode::UnitQuantityMismatch`] for
///   unit/quantity, [`DiagCode::BoundMismatch`] for min/max); no mutation.
/// - **R13.2** exactly 1 distinct value → propagate it to every member whose attribute is unset.
/// - 0 declared → nothing to do.
///
/// A naive single-sweep that *wrote mid-traversal* would be **non-confluent** (the blame for a
/// three-way conflict would depend on connection order); deciding on the gathered set removes that.
/// A *malformed* chained graph (`out → In → …`, where an `In` connector is wrongly reused as a
/// source — itself a load-failing `DirectionMismatch`) can place one connector in two clusters; even
/// there the `is_none` no-overwrite guard prevents any double-write and the pinned ascending
/// `roots.sort_unstable()` keeps the outcome **deterministic** (the transitive propagation is then
/// sort-ordered rather than confluent, but such a graph never passes [`validate`](crate::validate)).
/// Equality is **exact** (text by content, `Real` bounds by `to_bits`) — a deliberate tripwire
/// (`"K"` ≠ `"K "`). `displayUnit` divergence is the advisory R13.3 warning only (never an error,
/// never propagated). `nominal`/`unbounded` are **not** unified (R13.4) — those are the *only* two
/// §7.10 attributes excluded; `min`/`max` are NOT in R13.4 and ARE unified here.
pub(crate) fn unify_clusters(model: &mut ModelGraph, diags: &mut Findings) {
    let connector_attrs = model
        .connectors
        .iter()
        .map(|connector| connector.attrs.clone())
        .collect::<Vec<_>>();
    let boundary_attrs = model
        .boundary_outputs
        .iter()
        .map(|output| output.attrs.clone())
        .collect::<Vec<_>>();
    let deg = in_degrees(model);
    let n = model.connectors.len() as u32;

    // Accumulate star clusters by output-connector id.
    // HashMap is used only to accumulate; iteration is over a sorted key list so the emission is
    // deterministic regardless of graph shape (order-independent outright for the valid disjoint-star
    // case; see the type-doc above for the malformed-chain caveat).
    let mut clusters: HashMap<u32, ClusterEntries> = HashMap::new();
    for c in &model.connections {
        if c.from.0 >= n || c.to.0 >= n {
            continue; // out-of-range — check_connections reports it
        }
        if deg.get(c.to.0 as usize).copied().unwrap_or(0) != 1 {
            continue; // multiply-driven input — excluded for confluence (check_single_assignment errors)
        }
        clusters
            .entry(c.from.0)
            .or_default()
            .connectors
            .push(c.to.0);
    }
    for (index, output) in model.boundary_outputs.iter().enumerate() {
        let Some(source) = model.connectors.get(output.source.0 as usize) else {
            continue;
        };
        if source.dir != Dir::Out || !output.attrs.matches(source.value_type) {
            continue;
        }
        clusters
            .entry(output.source.0)
            .or_default()
            .boundary_outputs
            .push(index);
    }
    let mut roots: Vec<u32> = clusters.keys().copied().collect();
    roots.sort_unstable();

    let mut sizes = Vec::with_capacity(roots.len());
    for root in roots {
        let cluster = &clusters[&root];
        sizes.push((
            root,
            cluster.connectors.len() + 1,
            cluster.boundary_outputs.len(),
        ));
        let mut members: Vec<u32> = Vec::with_capacity(cluster.connectors.len() + 1);
        members.push(root);
        members.extend(cluster.connectors.iter().copied());
        let cluster_members = ClusterMembers {
            connectors: &members,
            boundary_outputs: &cluster.boundary_outputs,
        };
        for attr in [
            RealAttr::Unit,
            RealAttr::Quantity,
            RealAttr::Min,
            RealAttr::Max,
        ] {
            unify_real(model, cluster_members, attr, diags);
        }
        for attr in [IntAttr::Min, IntAttr::Max] {
            unify_int(model, cluster_members, attr, diags);
        }
        warn_display_unit_divergence(model, cluster_members, diags);
    }

    if !diags.iter().any(Diagnostic::is_error) {
        // Propagation can pair one member's `min` with another's `max`; an empty range it creates
        // is refused here, once per cluster, so the rollback below also undoes it (issue #378).
        for (root, connectors, boundary_outputs) in sizes {
            super::check_propagated_cluster(model, root, connectors, boundary_outputs, diags);
        }
    }
    if diags.iter().any(Diagnostic::is_error) {
        for (connector, attrs) in model.connectors.iter_mut().zip(connector_attrs) {
            connector.attrs = attrs;
        }
        for (output, attrs) in model.boundary_outputs.iter_mut().zip(boundary_attrs) {
            output.attrs = attrs;
        }
    }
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

/// Gather-then-decide one `Real` attribute over one star cluster (R13.1 conflict / R13.2 propagate).
fn unify_real(
    model: &mut ModelGraph,
    members: ClusterMembers<'_>,
    attr: RealAttr,
    diags: &mut Findings,
) {
    let mut declared: Vec<AttrVal> = Vec::new();
    for &m in members.connectors {
        if let Some(c) = model.connectors.get(m as usize)
            && let Some(v) = read_real(&c.attrs, attr)
        {
            declared.push(v);
        }
    }
    for &index in members.boundary_outputs {
        if let Some(output) = model.boundary_outputs.get(index)
            && let Some(value) = read_real(&output.attrs, attr)
        {
            declared.push(value);
        }
    }
    decide_and_apply(
        model,
        members,
        &declared,
        attr.label(),
        attr.conflict_code(),
        diags,
        |attrs, value| write_real(attrs, attr, value),
    );
}

/// Gather-then-decide one `Integer` bound over one star cluster.
fn unify_int(
    model: &mut ModelGraph,
    members: ClusterMembers<'_>,
    attr: IntAttr,
    diags: &mut Findings,
) {
    let mut declared: Vec<AttrVal> = Vec::new();
    for &m in members.connectors {
        if let Some(c) = model.connectors.get(m as usize)
            && let Some(ia) = c.attrs.as_integer()
        {
            let v = match attr {
                IntAttr::Min => ia.min,
                IntAttr::Max => ia.max,
            };
            if let Some(i) = v {
                declared.push(AttrVal::Int(i));
            }
        }
    }
    for &index in members.boundary_outputs {
        if let Some(output) = model.boundary_outputs.get(index)
            && let Some(ia) = output.attrs.as_integer()
        {
            let value = match attr {
                IntAttr::Min => ia.min,
                IntAttr::Max => ia.max,
            };
            if let Some(value) = value {
                declared.push(AttrVal::Int(value));
            }
        }
    }
    decide_and_apply(
        model,
        members,
        &declared,
        attr.label(),
        DiagCode::BoundMismatch,
        diags,
        |attrs, value| {
            if let (Attrs::Integer(ia), AttrVal::Int(i)) = (attrs, value) {
                match attr {
                    IntAttr::Min if ia.min.is_none() => ia.min = Some(*i),
                    IntAttr::Max if ia.max.is_none() => ia.max = Some(*i),
                    _ => {}
                }
            }
        },
    );
}

/// The shared R13.1/R13.2 decision: ≥ 2 distinct declared → conflict error (no mutation); exactly 1
/// → propagate to every member via `apply` (which itself no-ops on already-set slots).
fn decide_and_apply(
    model: &mut ModelGraph,
    members: ClusterMembers<'_>,
    declared: &[AttrVal],
    label: &str,
    conflict_code: DiagCode,
    diags: &mut Findings,
    apply: impl Fn(&mut Attrs, &AttrVal),
) {
    let Some(first) = declared.first() else {
        return; // 0 declared — nothing to unify
    };
    if declared.iter().all(|v| v.same(first)) {
        // R13.2: propagate the single agreed value to every unset member. Order-independent — the
        // value is identical regardless of which member it came from.
        let value = first.clone();
        for &m in members.connectors {
            if let Some(c) = model.connectors.get_mut(m as usize) {
                apply(&mut c.attrs, &value);
            }
        }
        for &index in members.boundary_outputs {
            if let Some(output) = model.boundary_outputs.get_mut(index) {
                apply(&mut output.attrs, &value);
            }
        }
    } else {
        // R13.1: ≥ 2 distinct declared values → hard error. Subject = the cluster's output
        // connector (the common driver, deterministic). Values are sorted for a stable message.
        let distinct = displayed_values(declared.iter().map(AttrVal::spelling).collect());
        let mut d = Diagnostic::error(
            conflict_code,
            format!(
                "connected cluster members declare conflicting {label} values {distinct}; \
                 §7.10 (R13.1) requires agreement"
            ),
        );
        if let Some(c) = members
            .connectors
            .first()
            .and_then(|&r| model.connectors.get(r as usize))
        {
            d = d.with_subject(subject_of(c));
        }
        diags.push(d);
    }
}

/// R13.3: divergent `displayUnit`s across a star are an advisory warning — non-computational, never
/// an error, never propagated.
fn warn_display_unit_divergence(
    model: &ModelGraph,
    members: ClusterMembers<'_>,
    diags: &mut Findings,
) {
    let mut declared: Vec<Arc<str>> = Vec::new();
    for &m in members.connectors {
        if let Some(c) = model.connectors.get(m as usize)
            && let Some(du) = read_display_unit(&c.attrs)
        {
            declared.push(du);
        }
    }
    for &index in members.boundary_outputs {
        if let Some(output) = model.boundary_outputs.get(index)
            && let Some(display_unit) = read_display_unit(&output.attrs)
        {
            declared.push(display_unit);
        }
    }
    if declared.len() < 2 || declared.iter().all(|v| v.as_ref() == declared[0].as_ref()) {
        return;
    }
    let distinct = displayed_values(declared);
    let mut d = Diagnostic::warning(
        DiagCode::DisplayUnitDivergence,
        format!(
            "connected cluster members declare divergent displayUnit values {distinct}; \
             non-computational, advisory only (§7.17, R13.3)"
        ),
    );
    if let Some(c) = members
        .connectors
        .first()
        .and_then(|&r| model.connectors.get(r as usize))
    {
        d = d.with_subject(subject_of(c));
    }
    diags.push(d);
}
