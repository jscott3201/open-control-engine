//! Validation orders findings by the complete model identity, even when two subjects display alike.
//! The text budget charges displayed messages and subjects. Per-record storage and the `sources`
//! map used for sorting are uncharged; the map holds handles to the original subject allocations.

use std::collections::HashMap;
use std::ops::Deref;
use std::sync::Arc;

use oce_diag::{Diagnostic, DiagnosticList};

#[derive(Debug, Default)]
pub(crate) struct Findings {
    list: DiagnosticList,
    // Each key is a displayed allocation kept alive by `list`; the value shares the model's IRI.
    sources: HashMap<*const u8, Arc<str>>,
}

impl Findings {
    pub(crate) fn has_ended(&self) -> bool {
        self.list.has_ended()
    }

    pub(crate) fn push(&mut self, diagnostic: Diagnostic) {
        self.raise(|| diagnostic);
    }

    pub(crate) fn raise(&mut self, build: impl FnOnce() -> Diagnostic) {
        let mut raw = None;
        self.list.raise(|| {
            let diagnostic = build();
            raw.clone_from(&diagnostic.subject);
            diagnostic
        });
        if let Some(raw) = raw
            && let Some(shown) = self.list.last().and_then(|d| d.subject.as_ref())
            && !Arc::ptr_eq(shown, &raw)
        {
            self.sources.insert(shown.as_ptr(), raw);
        }
    }

    pub(crate) fn into_parts(self) -> (DiagnosticList, HashMap<*const u8, Arc<str>>) {
        (self.list, self.sources)
    }
}

impl Deref for Findings {
    type Target = [Diagnostic];

    fn deref(&self) -> &[Diagnostic] {
        &self.list
    }
}
