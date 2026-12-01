//! A typed literal whose datatype is no absolute IRI is refused as `relative-iri` (issue #612,
//! owner ruling of 2026-12-01).
//!
//! A value's datatype is read by its last `#` or `/` segment, so `{"@value": "1.0", "@type":
//! "double"}` grounded as a double with no IRI at all, past the rule that holds every typing token
//! and identity to an absolute IRI (issue #636). Measured first: no tracked, vendored or library
//! document writes such a datatype (1,452 typed literals tracked, 737 in the library, every one
//! under `http://www.w3.org/2001/XMLSchema#`). The datatype is still never expanded against the
//! `@context`; it is held to absolute form as written.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

const K: &str = "http://example.org#R.con.k";
const Y: &str = "http://example.org#R.con.y";

/// A root holding one `Constant`, its parameter `k` bound to `value`.
fn document(value: Json) -> Json {
    json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": [
            { "@id": "http://example.org#R", "@type": "S231:Block",
              "S231:containsBlock": { "@id": "http://example.org#R.con" } },
            { "@id": "http://example.org#R.con",
              "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
              "S231:hasParameter": { "@id": K },
              "S231:hasOutput": { "@id": Y } },
            { "@id": K, "S231:value": value },
            { "@id": Y, "@type": "S231:RealOutput", "S231:isOfDataType": { "@id": "S231:Real" } }
        ]
    })
}

/// `doc` with the node `id`'s `key` set to `value`.
fn with(mut doc: Json, id: &str, key: &str, value: Json) -> Json {
    let node = doc["@graph"]
        .as_array_mut()
        .expect("@graph")
        .iter_mut()
        .find(|node| node["@id"] == id)
        .unwrap_or_else(|| panic!("no node `{id}`"));
    node[key] = value;
    doc
}

fn import(doc: &Json) -> Result<usize, CxfError> {
    let bytes = serde_json::to_vec(doc).expect("serialize");
    import_cxf(&bytes, &ResolveOptions::default()).map(|(graph, _)| graph.blocks.len())
}

fn refusal(doc: &Json) -> Vec<Diagnostic> {
    match import(doc) {
        Err(CxfError::Validation(diags)) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The refusal of a typed literal in `slot` on `owner` whose datatype is shown as `shown`.
fn relative(owner: &str, slot: &str, shown: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::RelativeIri,
        format!(
            "{slot} typed literal on node `{owner}` has the datatype {shown}, a relative IRI \
             reference, and the document declares no @base to resolve it against; write the \
             datatype as an absolute IRI, such as `http://www.w3.org/2001/XMLSchema#double`"
        ),
    )
    .with_subject(owner.to_owned())
}

fn typed(value: &str, datatype: &str) -> Json {
    json!({ "@value": value, "@type": datatype })
}

#[test]
fn an_absolute_datatype_loads_as_before() {
    for datatype in ["http://www.w3.org/2001/XMLSchema#double", "urn:x/double"] {
        assert_eq!(
            import(&document(typed("1.0", datatype))).expect("loads"),
            1,
            "{datatype}"
        );
    }
    // An absolute datatype whose last segment is no XML Schema type keeps its own refusal.
    assert_eq!(
        refusal(&document(typed("1.0", "xsd:double"))),
        [
            Diagnostic::error(DiagCode::GroundingFailed, "unknown XSD datatype xsd:double")
                .with_subject(K)
        ]
    );
}

#[test]
fn a_relative_datatype_is_refused_on_a_value_a_bound_and_a_term() {
    for (datatype, shown) in [
        ("double", "`double`"),
        ("XMLSchema#double", "`XMLSchema#double`"),
        ("2024:double", "`2024:double`"),
        ("", "\"\""),
        ("xsd:dou ble", "\"xsd:dou ble\""),
    ] {
        assert_eq!(
            refusal(&document(typed("1.0", datatype))),
            [relative(K, "S231:value", shown)],
            "{datatype:?}"
        );
    }
    // Each element of an array value.
    let doc = document(json!([
        typed("1.0", "double"),
        typed("2.0", "http://www.w3.org/2001/XMLSchema#double")
    ]));
    assert_eq!(refusal(&doc), [relative(K, "S231:value", "`double`")]);
    // A bound and a nominal on a connector, and a term.
    for (key, value, slot) in [
        ("S231:min", typed("0", "double"), "S231:min"),
        ("S231:max", typed("1", "double"), "S231:max"),
        ("S231:nominal", typed("1", "double"), "S231:nominal"),
        ("S231:unit", typed("K", "string"), "S231:unit"),
        (
            "S231:displayUnit",
            typed("degC", "string"),
            "S231:displayUnit",
        ),
        (
            "S231:quantity",
            typed("ThermodynamicTemperature", "string"),
            "S231:quantity",
        ),
    ] {
        let doc = with(document(json!(1.0)), Y, key, value);
        let shown = if slot.ends_with("nit") || slot.ends_with("quantity") {
            "`string`"
        } else {
            "`double`"
        };
        assert_eq!(refusal(&doc), [relative(Y, slot, shown)], "{key}");
    }
}

#[test]
fn a_long_datatype_is_quoted_in_64_bytes() {
    let long = format!("double{}", "x".repeat(200));
    let shown = format!("`{}…`", &long[..64]);
    assert_eq!(
        refusal(&document(typed("1.0", &long))),
        [relative(K, "S231:value", &shown)]
    );
}
