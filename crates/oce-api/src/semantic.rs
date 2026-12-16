//! Cold project annotations and their shared, offline codec.
//! An execution content ID does not identify this evidence. Keep the expanded
//! root, direction and subject with the ordered tuples for each model edition.
pub use oce_model::Dir;
pub use oce_model::interface::{
    Claim, Declaration, Endpoint, Evidence, Interface, Pattern, Projection, SemanticRecord, Source,
};
pub use oce_semantics::records::{
    Fault, MAX_ARRAY, MAX_HEADER, MAX_PAYLOAD, MAX_RECORDS, MAX_SUBJECT, MAX_TOTAL, PROPERTY,
    RecordBudget, RecordError,
};

impl crate::Engine {
    /// Imported interface and its checked source evidence, or `None` before load.
    /// Link indices are local to this model. Never persist them as identity.
    #[must_use]
    pub fn semantic_interface(&self) -> Option<&Interface> {
        #[cfg(test)]
        FORBID_READ.with(|guard| assert!(!guard.get(), "cold interface read"));
        self.model.interface.as_deref()
    }
}

#[cfg(test)]
thread_local! {
    static FORBID_READ:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}

impl crate::CatalogEntry {
    /// Explicit class declarations only. No registry class supplies evidence yet.
    #[must_use]
    pub fn semantic_records(&self) -> &'static [SemanticRecord] {
        &[]
    }
}

impl crate::CatalogPort {
    /// Explicit signature declarations only, never instance evidence.
    #[must_use]
    pub fn semantic_records(&self) -> &'static [SemanticRecord] {
        &[]
    }
}
