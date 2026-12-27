//! A typed literal's datatype is read only as an exact XML Schema IRI (issue #612, owner rulings
//! of 2026-12-01): one that is no absolute IRI is refused as `relative-iri` where the document is
//! expanded, and any other absolute one as `grounding-failed` where the value is grounded.
//!
//! A value's datatype was read by its last `#` or `/` segment, so `{"@value": "1.0", "@type":
//! "double"}` grounded as a double with no IRI at all, past the rule that holds every typing token
//! and identity to an absolute IRI (issue #636), and `http://example.org#double`, `urn:x/double`
//! or `http://evil.example/integer` were read as XML Schema types. Measured first: no tracked,
//! vendored or library document writes such a datatype (1,452 typed literals tracked, 737 in the
//! library, every one `http://www.w3.org/2001/XMLSchema#` and its name, written in full). The
//! datatype is still never expanded against the `@context`.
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
        Err(CxfError::Validation {
            diagnostics: diags, ..
        }) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The refusal of a typed literal in `slot` on `owner` whose datatype is shown as `shown`.
fn relative(owner: &str, slot: &str, shown: &str) -> Diagnostic {
    relative_about(owner, slot, shown, owner)
}

/// [`relative`] with the subject `subject`.
fn relative_about(owner: &str, slot: &str, shown: &str, subject: &str) -> Diagnostic {
    let location = if owner.is_empty() {
        "on a node without @id".to_owned()
    } else {
        format!("on node `{owner}`")
    };
    Diagnostic::error(
        DiagCode::RelativeIri,
        format!(
            "{slot} typed literal {location} has the datatype {shown}, a relative IRI \
             reference, and the document declares no @base to resolve it against; write the \
             datatype as an absolute IRI, such as `http://www.w3.org/2001/XMLSchema#double`"
        ),
    )
    .with_subject(subject.to_owned())
}

/// The refusal of `k`'s typed literal whose absolute datatype, quoted as `quoted`, is no XML
/// Schema datatype the engine reads.
fn unknown(quoted: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::GroundingFailed,
        format!(
            "typed literal datatype `{quoted}` is not an XML Schema datatype the engine reads; \
             write it in full as `http://www.w3.org/2001/XMLSchema#` followed by `double`, \
             `float`, `decimal`, `integer`, `int`, `long` or `boolean`"
        ),
    )
    .with_subject(K)
}

fn typed(value: &str, datatype: &str) -> Json {
    json!({ "@value": value, "@type": datatype })
}

#[test]
fn identity_is_not_a_vocabulary_term() {
    let mut empty = document(json!(1));
    empty["@graph"][1]["S231:hasParameter"]["@id"] = json!("");
    assert_eq!(refusal(&empty)[0].code, DiagCode::RelativeIri);
    for (index, key) in [
        (2, "@id"),
        (1, "S231:hasParameter"),
        (3, "S231:unit"),
        (3, "S231:displayUnit"),
        (3, "S231:quantity"),
    ] {
        let mut doc = document(json!(1));
        doc["@context"]["alias"] = json!(if index == 3 {
            "http://qudt.org/vocab/unit/K"
        } else {
            K
        });
        doc["@graph"][index][key] = if key == "@id" {
            json!("alias")
        } else {
            json!({"@id":"alias"})
        };
        assert_eq!(refusal(&doc)[0].code, DiagCode::RelativeIri, "{key}");
    }
    let mut doc = document(json!(1));
    doc["@context"]["number"] = json!("http://data.ashrae.org/S231#Real");
    doc["@context"]["setting"] = json!("http://data.ashrae.org/S231#value");
    doc["@graph"][2] = json!({"@id":K,"setting":1});
    doc["@graph"][3]["S231:isOfDataType"]["@id"] = json!("number");
    assert_eq!(import(&doc).unwrap(), 1);
}

#[test]
fn unused_terms_cannot_hide_invalid_identities() {
    for key in ["S231:quantity", "S231:unit", "S231:displayUnit"] {
        for term in [
            json!({"@id":""}),
            json!({"@id":" "}),
            json!({"@id":" urn:K"}),
            json!({"@id":"urn:K\u{200b}"}),
            json!({"@id":null}),
            json!({"@id":"","@value":"K","@type":"http://www.w3.org/2001/XMLSchema#string"}),
        ] {
            let mut doc = document(json!(1));
            doc["@graph"]
                .as_array_mut()
                .unwrap()
                .push(json!({"@id":"urn:unused",key:term}));
            let errors = refusal(&doc);
            assert_eq!(errors.len(), 1, "{key} {term}");
            assert_eq!(errors[0].code, DiagCode::MalformedDocument);
            assert_eq!(errors[0].subject.as_deref(), Some("urn:unused"));
            assert!(errors[0].message.starts_with(key));
            if term == json!({"@id":""}) {
                assert_eq!(
                    errors[0].message,
                    format!(
                        "{key} is an IRI node whose @id is empty or whitespace-only — malformed term"
                    )
                );
            }
        }
    }
}

#[test]
fn vocabulary_declarations_retain_all_types_when_read_as_data() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../third_party/modelica-buildings-cdl/cxf-core/CXF-Core.jsonld"
    ))
    .unwrap();
    let doc = oce_cxf::parse_document(&bytes).unwrap();
    let analog = doc
        .graph
        .iter()
        .find(|node| node.id == "S231:Analog")
        .unwrap();
    assert_eq!(
        analog.r#type.as_ref().unwrap().as_slice(),
        ["S231:AnalogDataType", "S231:DataType"]
    );
}

#[test]
fn only_one_instance_type_is_read() {
    let mut doc = document(json!(1));
    let class = doc["@graph"][1]["@type"].clone();
    doc["@graph"][1]["@type"] = json!([class]);
    assert_eq!(import(&doc).unwrap(), 1);
    for other in [json!("http://example.org#"), class.clone()] {
        doc["@graph"][1]["@type"] = json!([class, other]);
        assert_eq!(
            refusal(&doc),
            [Diagnostic::error(
                DiagCode::MalformedDocument,
                "an instance may declare at most one @type; write one IRI or a singleton array"
            )
            .with_subject("http://example.org#R.con")]
        );
    }
}

#[test]
fn foreign_primitive_names_are_not_datatypes() {
    for id in [Y, K] {
        for name in ["Real", "Boolean", "Integer", "String"] {
            for sep in ["/", "#", ":"] {
                let doc = with(
                    document(json!(1)),
                    id,
                    "S231:isOfDataType",
                    json!({"@id":format!("http://example.org{sep}{name}")}),
                );
                let token = format!("http://example.org{sep}{name}");
                assert_eq!(
                    refusal(&doc),
                    [foreign_primitive(&token, &format!("on node `{id}`"), id)]
                );
            }
        }
    }
}

fn foreign_primitive(token: &str, location: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(DiagCode::UnresolvedReference,format!(
        "S231:isOfDataType `{token}` {location} is unresolved; write primitive types in the S231 namespace"
    )).with_subject(subject.to_owned())
}

#[test]
fn foreign_primitive_diagnostics_bound_both_identifiers_and_fall_back_to_the_token() {
    let token = format!("urn:{}#Real", "x".repeat(1 << 20));
    let shown = format!("urn:{}…", "x".repeat(505));
    let owner = format!("urn:{}", "y".repeat(1 << 20));
    let owner_shown = format!("urn:{}…", "y".repeat(505));
    for (node_id, location, subject) in [
        ("", "on a node without @id".to_owned(), shown.as_str()),
        (
            owner.as_str(),
            format!("on node `{owner_shown}`"),
            owner_shown.as_str(),
        ),
    ] {
        let mut doc = document(json!(1));
        doc["@graph"].as_array_mut().unwrap().push(json!({
            "@id":node_id,"S231:isOfDataType":{"@id":token}
        }));
        assert_eq!(
            refusal(&doc),
            [foreign_primitive(&shown, &location, subject)]
        );
    }
}

#[test]
fn field_datatypes_are_checked_even_without_grounding() {
    for slot in [
        "S231:min",
        "S231:max",
        "S231:nominal",
        "S231:quantity",
        "S231:unit",
        "S231:displayUnit",
    ] {
        let numeric = matches!(slot, "S231:min" | "S231:max" | "S231:nominal");
        for name in [
            "boolean", "double", "float", "decimal", "integer", "int", "long", "string",
        ] {
            let mut doc = document(json!(1));
            let literal = typed("1", &format!("http://www.w3.org/2001/XMLSchema#{name}"));
            doc["@graph"]
                .as_array_mut()
                .unwrap()
                .push(json!({"@id":"urn:unused",slot:literal}));
            if name != "boolean" && numeric == (name != "string") {
                assert_eq!(import(&doc).unwrap(), 1);
            } else {
                assert_eq!(
                    refusal(&doc)[0].code,
                    DiagCode::GroundingFailed,
                    "{slot} {name}"
                );
            }
        }
    }
}

#[test]
fn invalid_lexical_text_is_bounded_before_quoting() {
    let doc = document(typed(
        &"x".repeat(1 << 20),
        "http://www.w3.org/2001/XMLSchema#double",
    ));
    let errors = refusal(&doc);
    assert_eq!(errors[0].code, DiagCode::GroundingFailed);
    assert!(errors[0].message.contains(&format!("{}…", "x".repeat(61))));
    assert!(errors[0].message.len() < 256);
}

#[test]
fn an_exact_xml_schema_datatype_loads() {
    for (name, lexical) in [
        ("double", "1.5"),
        ("float", "1.5"),
        ("decimal", "1.5"),
        ("integer", "7"),
        ("int", "7"),
        ("long", "7"),
    ] {
        let datatype = format!("http://www.w3.org/2001/XMLSchema#{name}");
        assert_eq!(
            import(&document(typed(lexical, &datatype))).expect("loads"),
            1,
            "{name}"
        );
    }
}

#[test]
fn any_other_absolute_datatype_is_refused_quoted_as_a_visible_excerpt() {
    // The old reading took the fragment after the last `#` or `/`, so the numeric ones loaded
    // (`7` under `http://evil.example/integer` as the Real 7.0); `urn:x/double` was pinned so.
    for (lexical, datatype) in [
        ("1.0", "urn:x/double"),
        ("1.0", "http://example.org#double"),
        ("7", "http://evil.example/integer"),
        ("true", "urn:x:y/boolean"),
        ("1.0", "xsd:foo/double"),
        ("1.0", "xsd:double"),
        ("1.0", "https://www.w3.org/2001/XMLSchema#double"),
        ("1.0", "http://www.w3.org/2001/XMLSchema#Double"),
        ("1.0", "http://www.w3.org/2001/XMLSchema/double"),
        ("1.0", "http://www.w3.org/2001/XMLSchema#string"),
    ] {
        assert_eq!(
            refusal(&document(typed(lexical, datatype))),
            [unknown(datatype)],
            "{datatype}"
        );
    }
    // `xsd:double` with `xsd` bound is refused alike: a datatype is never expanded.
    let mut doc = document(typed("1.0", "xsd:double"));
    doc["@context"]["xsd"] = json!("http://www.w3.org/2001/XMLSchema#");
    assert_eq!(refusal(&doc), [unknown("xsd:double")]);
    // A bidi control inside an XML Schema IRI is shown, never written as it is.
    let bidi = "http://www.w3.org/2001/XML\u{202E}Schema#double";
    assert_eq!(
        refusal(&document(typed("1.0", bidi))),
        [unknown("http://www.w3.org/2001/XML\\u{202E}Schema#double")]
    );
    // A 1 MiB datatype is quoted at the identifier limit.
    let long = format!("http://example.org/{}#double", "x".repeat(1 << 20));
    assert_eq!(
        refusal(&document(typed("1.0", &long))),
        [unknown(&format!("{}…", &long[..509]))]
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
    // Each element of an array value, wherever it stands.
    let exact = || typed("2.0", "http://www.w3.org/2001/XMLSchema#double");
    for values in [
        json!([typed("1.0", "double"), exact()]),
        json!([exact(), typed("1.0", "double")]),
        json!([exact(), exact(), typed("1.0", "double")]),
    ] {
        assert_eq!(
            refusal(&document(values.clone())),
            [relative(K, "S231:value", "`double`")],
            "{values}"
        );
    }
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
fn a_datatype_inside_the_identifier_limit_is_quoted_whole() {
    let long = format!("double{}", "x".repeat(200));
    let shown = format!("`{long}`");
    assert_eq!(
        refusal(&document(typed("1.0", &long))),
        [relative(K, "S231:value", &shown)]
    );
}

#[test]
fn on_a_node_with_no_id_the_subject_is_the_bare_visible_datatype() {
    for (datatype, shown, subject) in [
        ("double", "`double`", "double"),
        ("xsd:dou ble", "\"xsd:dou ble\"", "xsd:dou ble"),
        ("dou\u{200B}ble", "`dou\\u{200B}ble`", "dou\\u{200B}ble"),
    ] {
        let mut doc = document(json!(1.0));
        doc["@graph"]
            .as_array_mut()
            .expect("@graph")
            .push(json!({ "S231:value": typed("1.0", datatype) }));
        assert_eq!(
            refusal(&doc),
            [relative_about("", "S231:value", shown, subject)],
            "{datatype:?}"
        );
    }
}
