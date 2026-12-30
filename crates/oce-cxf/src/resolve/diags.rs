//! Deterministic resolver diagnostic subject and sort helpers.

use std::collections::HashMap;
use std::sync::Arc;

use crate::work;
use oce_diag::{DiagCode, Diagnostic, DiagnosticList};
use oce_model::{Connector, ConnectorId};

/// A connector with conflicting active owners, whether found before or after lowering.
pub(super) fn shared_instance_port() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "connector referenced by multiple instance ports",
    )
}

/// The diagnostic subject for a connector — its source IRI when known, else a synthetic id.
pub(super) fn subject_of(c: &Connector) -> Arc<str> {
    match &c.iri {
        Some(iri) => Arc::clone(iri),
        None => Arc::from(format!("connector#{}", c.id.0)),
    }
}

/// The refusal of an import that found `diagnostics`.
pub(super) fn refused(diagnostics: Vec<Diagnostic>) -> crate::CxfError {
    crate::CxfError::Validation { diagnostics }
}

/// Sort diagnostics into the pinned deterministic order: by the subject's `ConnectorId.0` ascending
/// (connector subjects first), then by `DiagCode` string, then message. Non-connector subjects sort
/// after all connectors (`u32::MAX`) by their raw subject string — total and panic-free.
pub(super) fn finalize_diags(
    diags: super::ResolverDiagnostics,
    conn_of_iri: &HashMap<&str, ConnectorId>,
) -> Vec<Diagnostic> {
    let (list, sources) = diags.into_list();
    sort_findings(list, conn_of_iri, &sources)
}

pub(super) fn sort_findings(
    diags: DiagnosticList,
    conn_of_iri: &HashMap<&str, ConnectorId>,
    sources: &HashMap<*const u8, Arc<str>>,
) -> Vec<Diagnostic> {
    // Resolve a subject IRI to its `ConnectorId.0`: either via a real source IRI (in `conn_of_iri`)
    // OR the synthetic `connector#N` form `subject_of` mints for an IRI-less connector. Both must
    // map to the numeric id so the structural diagnostics (single-assignment / direction / type) —
    // which are IRI-less in practice — sort by ascending `ConnectorId.0` per the pinned rule, not
    // by lexicographic string order (where `connector#10` would precede `connector#3`).
    fn source<'a>(
        subject: &'a Arc<str>,
        sources: &'a HashMap<*const u8, Arc<str>>,
    ) -> &'a Arc<str> {
        sources.get(&subject.as_ptr()).unwrap_or(subject)
    }
    let key_cid = |d: &Diagnostic| -> u32 {
        d.subject
            .as_ref()
            .map(|s| source(s, sources).as_ref())
            .and_then(|s| {
                work::read_text(s);
                conn_of_iri.get(s).map(|c| c.0).or_else(|| {
                    s.strip_prefix("connector#")
                        .and_then(|n| n.parse::<u32>().ok())
                })
            })
            .unwrap_or(u32::MAX)
    };
    // Each distinct subject allocation is keyed once: a long subject shared by a whole fan-out's
    // diagnostics would otherwise be hashed on every comparison (GitHub issue #480). The memo is
    // keyed by allocation address while every subject is alive, so it only ever answers what
    // `key_cid` would; the sort order is unchanged.
    let mut keys_by_allocation: HashMap<*const u8, u32> = HashMap::new();
    let (listed, closing) = diags.into_parts();
    let mut keyed: Vec<(u32, Diagnostic)> = listed
        .into_iter()
        .map(|diagnostic| {
            let key = match &diagnostic.subject {
                Some(subject) => *keys_by_allocation
                    .entry(Arc::as_ptr(subject).cast::<u8>())
                    .or_insert_with(|| key_cid(&diagnostic)),
                None => key_cid(&diagnostic),
            };
            (key, diagnostic)
        })
        .collect();
    keyed.sort_by(|(a_key, a), (b_key, b)| {
        if matches!((&a.subject, &b.subject), (Some(a), Some(b)) if Arc::ptr_eq(a, b)) {
            return a
                .code
                .as_str()
                .cmp(b.code.as_str())
                .then_with(|| a.message.cmp(&b.message));
        }
        a_key
            .cmp(b_key)
            .then_with(|| {
                a.subject
                    .as_ref()
                    .map(|s| source(s, sources))
                    .cmp(&b.subject.as_ref().map(|s| source(s, sources)))
            })
            .then_with(|| a.code.as_str().cmp(b.code.as_str()))
            .then_with(|| a.message.cmp(&b.message))
    });
    keyed
        .into_iter()
        .map(|(_, diagnostic)| diagnostic)
        .chain(closing)
        .collect()
}

#[cfg(test)]
#[path = "diags_tests.rs"]
mod tests;
