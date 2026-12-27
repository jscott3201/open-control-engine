//! A block whose `@type` names no class is refused by the facade at import, with the reader's
//! diagnostic, and no longer later at the content id (issue #612).
//!
//! Such a block (`@type` `http://example.org#`, its fragment empty) imported with an empty class
//! path; `Engine::load_cxf` then refused it at the content id as `UnregisteredClass`, a typed error
//! with no diagnostic. The reader now refuses it as `class-not-found`, subject the block, and the
//! facade loads nothing.

use oce_api::{DiagCode, Diagnostic, Engine, OcError};
use serde_json::json;

const CON: &str = "http://example.org#R.con";

#[test]
fn a_block_whose_type_names_no_class_is_refused_at_import_and_loads_nothing() {
    let doc = json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": [
            { "@id": "http://example.org#R", "@type": "S231:Block",
              "S231:containsBlock": { "@id": CON } },
            { "@id": CON, "@type": "http://example.org#",
              "S231:hasParameter": { "@id": "http://example.org#R.con.k" },
              "S231:hasOutput": { "@id": "http://example.org#R.con.y" } },
            { "@id": "http://example.org#R.con.k", "S231:value": 1.0 },
            { "@id": "http://example.org#R.con.y", "@type": "S231:RealOutput",
              "S231:isOfDataType": { "@id": "S231:Real" } }
        ]
    });
    let bytes = serde_json::to_vec(&doc).expect("serialize");
    let mut engine = Engine::new();
    let error = engine.load_cxf(&bytes).expect_err("refused");
    assert!(matches!(error, OcError::Cxf { .. }), "{error:?}");
    assert_eq!(
        error.diagnostics(),
        [Diagnostic::error(
            DiagCode::ClassNotFound,
            "`@type` `http://example.org#` names no block class: nothing follows its `#` once \
             the `Buildings.Controls.OBC.` package is taken off",
        )
        .with_subject(CON)]
    );
    assert!(engine.content_id().is_err());
}
