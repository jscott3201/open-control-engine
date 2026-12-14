//! Displayed findings and the complete identities used to order them.

use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::sync::Arc;

use oce_diag::{Diagnostic, DiagnosticList, IDENTIFIER_BYTES, is_cxf_invisible, quoted_identifier};

/// Only a subject whose display differs from its identity needs a separate sort key.
/// Findings about the same identity share both allocations. Different identities whose
/// excerpts coincide get distinct display allocations, so they still sort independently.
pub(crate) struct ResolverDiagnostics {
    // Stable addresses in the expanded graph, never display excerpts. Only specialization
    // records keys, at most one per listed parse refusal plus the one closing the list.
    unpaid: HashSet<(*const u8, *const crate::dto::Node)>,
    /// A speculative endpoint read must not turn a budget refusal into success (#1044).
    pub(super) comparison_failure: Option<Diagnostic>,
    list: DiagnosticList,
    displays: HashMap<Arc<str>, Arc<str>>,
    /// Only addresses of keys owned by `displays`: the allocations live until sorting.
    shared_displays: HashMap<*const u8, Arc<str>>,
}

impl ResolverDiagnostics {
    pub(crate) fn new() -> Self {
        Self {
            unpaid: HashSet::new(),
            comparison_failure: None,
            list: DiagnosticList::with_displayed_subjects(),
            displays: HashMap::new(),
            shared_displays: HashMap::new(),
        }
    }

    pub(crate) fn binding_failure(
        &mut self,
        owner: &str,
        node: &crate::dto::Node,
        error: &crate::ground::GroundErr,
        specializing: bool,
    ) {
        if matches!(error, crate::ground::GroundErr::ParseBudget(_)) {
            let key = (owner.as_ptr(), std::ptr::from_ref(node));
            if self.unpaid.contains(&key) {
                return;
            }
            if specializing && !self.list.has_ended() {
                self.unpaid.insert(key);
            }
        } else if specializing {
            return;
        }
        self.raise_borrowed(|| crate::ground::grounding_finding(error, &node.id, owner));
    }

    pub(crate) fn push(&mut self, mut finding: Diagnostic) {
        if !self.list.has_ended()
            && let Some(subject) = &mut finding.subject
            && (subject.len() > IDENTIFIER_BYTES || subject.contains(is_cxf_invisible))
        {
            if let Some(display) = self.shared_displays.get(&subject.as_ptr()) {
                *subject = Arc::clone(display);
            } else {
                let display = self.displays.entry(Arc::clone(subject)).or_insert_with(|| {
                    let display: Arc<str> = Arc::from(quoted_identifier(subject));
                    self.shared_displays
                        .insert(subject.as_ptr(), Arc::clone(&display));
                    display
                });
                *subject = Arc::clone(display);
            }
        }
        self.list.push(finding);
    }

    pub(crate) fn raise(&mut self, build: impl FnOnce() -> Diagnostic) {
        if self.list.has_ended() {
            self.list.raise(build);
        } else {
            self.push(build());
        }
    }

    /// Build an open-list finding with a borrowed identity. Repeated listings of the
    /// same long node can use its existing display without first copying its source.
    pub(crate) fn raise_borrowed<'a>(&mut self, build: impl FnOnce() -> (Diagnostic, &'a str)) {
        if self.list.has_ended() {
            self.list.raise(|| build().0);
            return;
        }
        let (finding, raw) = build();
        if let Some(display) = self.displays.get(raw) {
            self.list.push(finding.with_subject(Arc::clone(display)));
        } else {
            self.push(finding.with_subject(raw));
        }
    }

    pub(crate) fn raise_on(&mut self, subject: &str, build: impl FnOnce() -> Diagnostic) {
        self.raise_borrowed(|| (build(), subject));
    }

    pub(super) fn into_list(self) -> (DiagnosticList, HashMap<*const u8, Arc<str>>) {
        let sources = self
            .displays
            .into_iter()
            .map(|(raw, display)| (display.as_ptr(), raw))
            .collect();
        (self.list, sources)
    }
}

impl std::fmt::Debug for ResolverDiagnostics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.list.fmt(f)
    }
}

impl Deref for ResolverDiagnostics {
    type Target = DiagnosticList;
    fn deref(&self) -> &Self::Target {
        &self.list
    }
}

#[cfg(test)]
impl IntoIterator for ResolverDiagnostics {
    type Item = Diagnostic;
    type IntoIter = std::vec::IntoIter<Diagnostic>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.into_iter()
    }
}
