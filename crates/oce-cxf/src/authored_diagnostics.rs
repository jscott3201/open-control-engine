//! Sort keys for findings raised during parsing and expansion, before connector IDs exist.

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use oce_diag::{Diagnostic, DiagnosticList};

/// The list contains only displayed text. When a group of findings names one source ID,
/// keep that ID once for the sorter, only if its display differs.
#[derive(Debug)]
pub(crate) struct AuthoredDiagnostics {
    list: DiagnosticList,
    sources: HashMap<*const u8, Arc<str>>,
}

impl Default for AuthoredDiagnostics {
    fn default() -> Self {
        Self {
            list: DiagnosticList::with_displayed_subjects(),
            sources: HashMap::new(),
        }
    }
}

impl AuthoredDiagnostics {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// All findings since `start` with a subject identify `raw`. The closing finding has
    /// no subject. A displayed allocation lives in the list until sorting has finished.
    pub(crate) fn remember_source(&mut self, start: usize, raw: &str) {
        let mut source = None;
        for diagnostic in &self.list[start..] {
            if let Some(shown) = &diagnostic.subject
                && shown.as_ref() != raw
            {
                self.sources
                    .entry(shown.as_ptr())
                    .or_insert_with(|| Arc::clone(source.get_or_insert_with(|| Arc::from(raw))));
            }
        }
    }

    pub(crate) fn raise_on(&mut self, raw: &str, build: impl FnOnce() -> Diagnostic) {
        let start = self.list.len();
        self.list.raise(build);
        self.remember_source(start, raw);
    }

    /// Attribute an admitted finding to a source allocation already shared by its producer.
    pub(crate) fn push_with_source(&mut self, diagnostic: Diagnostic, source: Option<&Arc<str>>) {
        self.list.push(diagnostic);
        if let Some(raw) = source
            && !self.list.has_ended()
            && let Some(shown) = self.list.last().and_then(|d| d.subject.as_ref())
            && shown != raw
        {
            self.sources
                .entry(shown.as_ptr())
                .or_insert_with(|| Arc::clone(raw));
        }
    }

    pub(crate) fn into_list(self) -> (DiagnosticList, HashMap<*const u8, Arc<str>>) {
        (self.list, self.sources)
    }
}

impl Deref for AuthoredDiagnostics {
    type Target = DiagnosticList;
    fn deref(&self) -> &DiagnosticList {
        &self.list
    }
}

impl DerefMut for AuthoredDiagnostics {
    fn deref_mut(&mut self) -> &mut DiagnosticList {
        &mut self.list
    }
}

#[cfg(test)]
impl IntoIterator for AuthoredDiagnostics {
    type Item = Diagnostic;
    type IntoIter = std::vec::IntoIter<Diagnostic>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.into_iter()
    }
}
