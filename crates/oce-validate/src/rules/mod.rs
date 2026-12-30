//! Rule implementations and deterministic diagnostic ordering for the deep load gate.
//!
//! Every check here is **total and panic-free** on *any* [`ModelGraph`] — including a
//! structurally-malformed, hand-built one whose ids are out of range or whose [`oce_model::Attrs`] variant
//! violates the R5 tag invariant (a public struct literal can do this, bypassing the checked
//! [`oce_model::Connector::with_attrs`] constructor). Every block/connector/connection index is
//! bounds-checked before use and every `Real`-attribute read goes through
//! [`oce_model::Attrs::as_real`] (which yields `None` on a mismatched tag) rather than an unwrap.
//! A malformed graph yields a [`oce_diag::DiagCode::MalformedDocument`] diagnostic, never an abort
//! (`08` R-ERR-1 / the safety-critical testing standard).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use oce_diag::Diagnostic;
use oce_model::{BlockInstance, Connector, ConnectorId, ModelGraph};

mod block_params;
mod crossed_bounds;
mod finite_bounds;
mod label_budget;
mod number_text;
mod params;
mod params_absent;
mod params_arrays;
mod params_declared;
mod params_element_names;
mod params_finite;
mod params_flattened;
mod params_kinds;
mod params_quotient;
mod stage_hold;
mod structural;
mod unify;

pub(crate) use block_params::{check_block, check_block_params};
pub(crate) use crossed_bounds::check_crossed_bounds;
pub(crate) use finite_bounds::check_finite_bounds;
pub(crate) use label_budget::check_label_budget;
#[cfg(test)]
pub(crate) use label_budget::{MAX_DOCUMENT_LABEL_BYTES, document_label_bytes};
pub(crate) use structural::{
    check_arena_ids, check_boundary_outputs, check_connections, check_port_types,
    check_single_assignment,
};
pub(crate) use unify::unify_clusters;

// ---- shared helpers -------------------------------------------------------------------------

/// The diagnostic subject for a connector — its source IRI when known, else a synthetic
/// `connector#N` id. **Ported verbatim from `oce-cxf` `resolve.rs`** so resolve-time and
/// validate-time diagnostics share one subject convention; [`finalize_diags`] parses the synthetic
/// form back to a numeric id so IRI-less structural diagnostics still sort by ascending
/// `ConnectorId.0` (not lexicographically, where `connector#10` would precede `connector#3`).
pub(crate) fn subject_of(c: &Connector) -> Arc<str> {
    match &c.iri {
        Some(iri) => Arc::clone(iri),
        None => Arc::from(format!("connector#{}", c.id.0)),
    }
}

/// The diagnostic subject for a block — its source instance IRI when known, else a synthetic
/// `block#N` id. [`finalize_diags`] parses the synthetic form so block diagnostics sort by
/// ascending [`oce_model::BlockId`] rather than lexicographically.
pub(crate) fn block_subject_of(blk: &BlockInstance) -> Arc<str> {
    match &blk.instance_iri {
        Some(iri) => Arc::clone(iri),
        None => Arc::from(format!("block#{}", blk.id.0)),
    }
}

/// Build the lookup `source-IRI → ConnectorId` map [`finalize_diags`] uses to resolve a real
/// connector IRI back to its numeric id. Only connectors that carry an `iri` appear (hand-built
/// connectors typically do not — their diagnostics use the synthetic `connector#N` subject). An
/// IRI several connectors carry maps to the last of them in arena order.
///
/// Every input a boundary input drives holds the boundary's IRI as one shared allocation. The
/// connectors are walked last to first and an allocation already entered is skipped by its address
/// and length, which name the same text, so a boundary's IRI is hashed once rather than once for
/// each input it drives (issue #811). The first entry of a key in that walk is the last connector
/// carrying it, as when every connector was entered in order and each overwrote the one before.
pub(crate) fn conn_of_iri(model: &ModelGraph) -> HashMap<&str, ConnectorId> {
    let mut map = HashMap::new();
    let mut entered: HashSet<(*const u8, usize)> = HashSet::new();
    for connector in model.connectors.iter().rev() {
        let Some(iri) = connector.iri.as_deref() else {
            continue;
        };
        if entered.insert((iri.as_ptr(), iri.len())) {
            map.entry(iri).or_insert(connector.id);
        }
    }
    map
}

/// In-degree of every connector (count of connections whose `to` is that connector). Out-of-range
/// `to` endpoints are skipped here (they are reported as [`oce_diag::DiagCode::MalformedDocument`] by
/// [`structural::check_connections`]); the returned vector is dense over `connectors.len()`.
pub(super) fn in_degrees(model: &ModelGraph) -> Vec<u32> {
    let mut deg = vec![0u32; model.connectors.len()];
    for c in &model.connections {
        let to = c.to.0 as usize;
        if to < deg.len() {
            deg[to] += 1;
        }
    }
    deg
}

// ---- deterministic diagnostic ordering ------------------------------------------------------

/// Sort diagnostics into the pinned deterministic order: connector subjects by `ConnectorId.0`,
/// then block subjects by `BlockId.0`, then other subjects. Ties sort by full subject spelling,
/// `DiagCode` string and message. Synthetic `connector#N` and `block#N` subjects are parsed numerically so
/// IRI-less structural diagnostics never sort lexicographically (`#10` before `#3`). **Ported from
/// `oce-cxf` `resolve.rs`** for connector subjects so the resolver's and the validator's diagnostic
/// streams use one ordering discipline (`_spec/11-m1-cxf-plan.md` §2 determinism rule).
pub(crate) fn finalize_diags(
    mut diags: Vec<Diagnostic>,
    conn_of_iri: &HashMap<&str, ConnectorId>,
    sources: &HashMap<*const u8, Arc<str>>,
) -> Vec<Diagnostic> {
    fn source<'a>(d: &'a Diagnostic, sources: &'a HashMap<*const u8, Arc<str>>) -> Option<&'a str> {
        let shown = d.subject.as_deref()?;
        Some(sources.get(&shown.as_ptr()).map_or(shown, Arc::as_ref))
    }
    let subject_key = |s: Option<&str>| -> (u8, u32) {
        let Some(s) = s else {
            return (2, u32::MAX);
        };
        #[cfg(test)]
        ordering_tests::LOOKUPS.with(|n| n.set(n.get() + 1));
        if let Some(c) = conn_of_iri.get(s) {
            return (0, c.0);
        }
        if let Some(id) = s
            .strip_prefix("connector#")
            .and_then(|num| num.parse::<u32>().ok())
        {
            return (0, id);
        }
        if let Some(id) = s
            .strip_prefix("block#")
            .and_then(|num| num.parse::<u32>().ok())
        {
            return (1, id);
        }
        (2, u32::MAX)
    };
    let details = |a: &Diagnostic, b: &Diagnostic| {
        a.code
            .as_str()
            .cmp(b.code.as_str())
            .then_with(|| a.message.cmp(&b.message))
    };
    // The standalone parameter pass can have thousands of separately allocated `block#0`
    // subjects. If every displayed subject is its source and all are equal, only details sort.
    if sources.is_empty()
        && diags
            .windows(2)
            .all(|pair| pair[0].subject == pair[1].subject)
    {
        diags.sort_by(details);
        return diags;
    }

    // Resolve each allocation once, then order just the distinct allocations by the original
    // numeric key and full spelling. Equal spellings in separate allocations get the same
    // rank. Addresses (including str length) identify live storage, never decide order.
    let allocation = |s: Option<&str>| s.map(|s| (s.as_ptr(), s.len()));
    let mut ranks = HashMap::new();
    let mut subjects = Vec::new();
    for diagnostic in &diags {
        let s = source(diagnostic, sources);
        ranks.entry(allocation(s)).or_insert_with(|| {
            subjects.push((subject_key(s), s));
            0
        });
    }
    subjects.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| compare_subject_text(a.1, b.1)));
    let tied = |a: &(_, Option<&str>), b: &(_, Option<&str>)| {
        a.0 == b.0 && compare_subject_text(a.1, b.1).is_eq()
    };
    for (rank, group) in subjects.chunk_by(tied).enumerate() {
        for (_, subject) in group {
            ranks.insert(allocation(*subject), rank);
        }
    }
    let rank = |d: &Diagnostic| ranks[&allocation(source(d, sources))];
    diags.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| details(a, b)));
    diags
}

fn compare_subject_text(left: Option<&str>, right: Option<&str>) -> std::cmp::Ordering {
    #[cfg(test)]
    ordering_tests::TEXT_COMPARISONS.with(|n| n.set(n.get() + 1));
    left.cmp(&right)
}

#[cfg(test)]
mod ordering_tests;
