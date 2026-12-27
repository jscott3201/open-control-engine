//! The text and the causes of each error case whose field had no name before issue #1387, as they
//! were recorded before it got one. A host logs these texts and walks the causes, so a name must
//! change neither.
//!
//! A storage adapter writes these cases out itself, as this file does.

use std::error::Error;

use oce_store::{DomainKey, StoreError};

#[test]
fn a_named_field_leaves_the_text_and_adds_no_cause() {
    for (error, text) in [
        (
            StoreError::NotFound {
                key: DomainKey::new("urn:ahu"),
            },
            "element not found: DomainKey(\"urn:ahu\")",
        ),
        (
            StoreError::ModelNotLoaded {
                key: DomainKey::new("urn:ahu"),
            },
            "model not loaded: DomainKey(\"urn:ahu\")",
        ),
        (
            StoreError::Durability {
                detail: "no space".to_owned(),
            },
            "durable write failed (window may be lost): no space",
        ),
        (
            StoreError::Validation {
                detail: "no such class".to_owned(),
            },
            "schema/validation rejected at commit: no such class",
        ),
        (
            StoreError::Backend {
                detail: "connection lost".to_owned(),
            },
            "backend error: connection lost",
        ),
        (
            StoreError::Unsupported {
                detail: "snapshots",
            },
            "operation unsupported by this backend: snapshots",
        ),
        (
            StoreError::RetrievalUnsupported {
                detail: "only exact tags",
            },
            "retrieval unsupported by this backend: only exact tags",
        ),
    ] {
        assert_eq!(error.to_string(), text);
        assert!(error.source().is_none(), "the cause of {text:?}");
    }
}
