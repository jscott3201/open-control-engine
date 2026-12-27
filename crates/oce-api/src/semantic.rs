//! Cold project annotations and their shared, offline codec.
//! An execution content ID does not identify this evidence. Keep the expanded
//! root, direction and subject with the ordered tuples for each model edition.
//!
//! ```
//! use oce_api::semantic::{Claim, RecordBudget};
//! let mut budget = RecordBudget::default(); // one per document
//! let text = r#"[{"language":"OCE-Point","version":"1","format":"application/json","payload":"{\"label\":\"fan\",\"provisional\":false}"}]"#;
//! let (records, claims) = budget.decode(text).unwrap();
//! let label = &claims["label"];
//! let source = &label.sources[label.effective.unwrap()];
//! assert_eq!(source.claim, Claim::Text("fan".into()));
//! assert_eq!(records[source.ordinal].language, "OCE-Point");
//! assert_eq!(RecordBudget::default().encode(&records).unwrap().as_deref(), Some(text));
//! ```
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
    static FORBID_READ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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

#[cfg(test)]
#[test]
fn cold_access_trips_on_an_explicit_read_but_not_named_or_slot_ticks() {
    use crate::{Engine, Value};
    let mut e = Engine::new();
    let mut document: serde_json::Value = serde_json::from_str(include_str!(
        "../../oce-cxf/tests/fixtures/minimal_loop.jsonld"
    ))
    .unwrap();
    let path = "http://example.org#MinLoop.uSet";
    let node = document["@graph"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["@id"] == path)
        .unwrap();
    node[PROPERTY] =
        serde_json::json!(r#"[{"language":"V","version":"1","format":"a/b","payload":"cold"}]"#);
    node[crate::engineering::PROPERTY] = serde_json::json!(r#"{"trend":{"interval":0.5}}"#);
    let _ = e.load_cxf(&serde_json::to_vec(&document).unwrap()).unwrap();
    let slots = e.frame_slots().unwrap();
    FORBID_READ.with(|guard| {
        guard.set(true);
        let read =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.semantic_interface()));
        assert!(read.is_err());
        let frame = e.prepare_frame(0., &[(path, Value::Real(1.))]).unwrap();
        e.execute_frame(frame).unwrap();
        e.execute_slots(&slots, 1., &[Value::Real(-0.)]).unwrap();
        guard.set(false);
    });
    assert_eq!(
        e.semantic_interface().unwrap().declarations[0].records[0].payload,
        "cold"
    );
    assert_eq!(
        e.semantic_interface().unwrap().declarations[0]
            .io
            .unwrap()
            .trend
            .unwrap()
            .interval
            .to_bits(),
        0.5f64.to_bits()
    );
}
