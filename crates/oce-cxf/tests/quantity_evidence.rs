//! Independent extractor spellings and negative controls, before propagation.
mod aliases;

use crate::unit_documents::*;
use oce_cxf::{CxfError, import_cxf, parse_document, write_document};
use oce_diag::DiagCode::{
    self, MalformedDocument, NonSubsetConstruct, RelativeIri, VocabularyNamespaceMismatch,
};
use serde_json::{Value as Json, json};

const KIND: &str = "qudt:hasQuantityKind";
const MARK: &str = "qudt:isDeltaQuantity";
const TEXT: &str = "S231:hasQuantityKind";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const Q: &str = "http://qudt.org/vocab/quantitykind/";

fn base(schema: &str) -> Json {
    document(
        json!({"S231":S231,"qudt":schema,"q":Q,"a":format!("{schema}has"),
        "b":format!("{schema}isDelta"),"kind":format!("{schema}hasQuantityKind"),
        "flag":format!("{schema}isDeltaQuantity"),"s":format!("{S231}hasQuantity"),
        "literal":format!("{S231}hasQuantityKind"), "t":XSD,
        "bool":format!("{XSD}boolean"), "text":format!("{XSD}string"),
        "pressure":format!("{Q}Pressure")}),
    )
}

fn pressure() -> Json {
    with(base(QUDT_SLASH), PORT, KIND, json!({"@id":"q:Pressure"}))
}

#[test]
fn a_signature_peer_without_a_node_can_receive_but_not_supply_a_label() {
    let mut doc = with(base(QUDT_SLASH), ROOT_OUTPUT, TEXT, json!("Custom"));
    let implicit = "http://example.org#U.gai.u";
    doc["@graph"]
        .as_array_mut()
        .unwrap()
        .retain(|n| n["@id"] != implicit);
    let mut graph = loaded(&doc);
    let _ = oce_validate::unify_and_validate(&mut graph).unwrap();
    for path in [implicit, "http://example.org#U.add.y"] {
        let c = graph
            .connectors
            .iter()
            .find(|c| c.iri.as_deref() == Some(path))
            .unwrap();
        assert_eq!(
            c.attrs.as_real().unwrap().quantity.as_deref(),
            Some("Custom")
        );
    }
    let sources: Vec<_> = graph
        .signals
        .iter()
        .flatten()
        .filter(|e| !e.declarations.is_empty())
        .collect();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].iri.as_ref(), ROOT_OUTPUT);
    assert_eq!(sources[0].declarations[0].key.as_ref(), TEXT);
}

#[test]
fn unresolved_types_keep_their_original_refusal_and_never_assume_real() {
    for role in CONNECTOR_ROLES {
        let invalid = with(
            base(QUDT_SLASH),
            role,
            "S231:isOfDataType",
            json!({"@id":"urn:no-type"}),
        );
        let baseline = refusal(&invalid);
        assert!(
            baseline
                .iter()
                .any(|e| e.code == DiagCode::UnresolvedReference
                    && e.subject.as_deref() == Some("urn:no-type"))
        );
        for doc in [
            with(invalid.clone(), role, TEXT, json!("PressureDifference")),
            with(
                with(invalid, role, KIND, json!({"@id":"q:Pressure"})),
                role,
                MARK,
                json!(true),
            ),
        ] {
            assert_eq!(refusal(&doc), baseline);
        }
    }
}

#[test]
fn alias_flood_has_one_bounded_duplicate_per_extra_key_and_a_last_truncation_record() {
    let mut doc = base(QUDT_HASH);
    let long = format!("urn:{}", "x".repeat(1024));
    node_mut(&mut doc, PORT).insert("@id".into(), json!(long));
    node_mut(&mut doc, "http://example.org#U.add")["S231:hasInput"][0]["@id"] = json!(long);
    let mut aliases = serde_json::Map::new();
    for i in 0..16000 {
        let alias = format!("claim_{i:05}");
        doc["@context"][&alias] = json!(format!("{S231}hasQuantityKind"));
        aliases.insert(alias, json!("Same"));
    }
    node_mut(&mut doc, &long).extend(aliases);
    // Process these after the flood. A duplicate suppresses decoding, and a
    // relative IRI suppresses the marker check even after the list closes.
    doc["@graph"]
        .as_array_mut()
        .unwrap()
        .sort_by_key(|n| n["@id"] != long);
    let doc = with(
        with(doc, ROOT_OUTPUT, "kind", json!({"@id":"relative"})),
        ROOT_OUTPUT,
        "literal",
        json!(5),
    );
    let doc = with(
        with(doc, ROOT_INPUT, "kind", json!({"@id":"relative"})),
        ROOT_INPUT,
        "flag",
        json!(false),
    );
    let errors = refusal(&doc);
    let (closing, listed) = errors.split_last().unwrap();
    assert_eq!(closing.code, DiagCode::ResourceLimitExceeded);
    assert!(
        closing
            .message
            .starts_with(&format!("{} more diagnostic(s)", 15999 + 2 - listed.len()))
    );
    let subject = oce_diag::quoted_identifier(&long);
    let mut total = 0;
    for (i, err) in listed.iter().enumerate() {
        assert_eq!(
            (err.code, err.subject.as_deref()),
            (MalformedDocument, Some(subject.as_str()))
        );
        assert_eq!(
            err.message,
            format!(
                "property `claim_{:05}` duplicates a quantity declaration",
                i + 1
            )
        );
        total += subject.len() + err.message.len();
    }
    assert!(total <= 8 << 20 && total + subject.len() + listed[0].message.len() > 8 << 20);
}

#[test]
fn many_bad_keys_share_one_binding_and_report_in_subject_order() {
    let mut doc = base(QUDT_HASH);
    // Each distinct alias expands to a malformed spelling; no winner or orphan.
    for i in 0..128 {
        let alias = format!("x{i:03}");
        doc["@context"][&alias] = json!(format!("{QUDT_HASH}isdeltaquantity"));
        for role in [ROOT_OUTPUT, PORT] {
            node_mut(&mut doc, role).insert(alias.clone(), json!(true));
        }
    }
    let errors = refusal(&doc);
    assert_eq!(errors.len(), 256);
    for (index, d) in errors.iter().enumerate() {
        assert_eq!(d.code, MalformedDocument);
        assert_eq!(
            d.subject.as_deref(),
            Some(if index < 128 { PORT } else { ROOT_OUTPUT })
        );
        assert!(
            d.message
                .starts_with(&format!("property `x{:03}`", index % 128))
        );
    }
    doc["@graph"].as_array_mut().unwrap().reverse();
    assert_eq!(refusal(&doc), errors);
}

fn refused(doc: &Json, code: DiagCode) {
    let errors = refusal(doc);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        (errors[0].code, errors[0].subject.as_deref()),
        (code, Some(PORT)),
        "{errors:?}"
    );
    assert!(errors[0].message.len() < 1024);
}

#[test]
fn schema_and_datatype_aliases_do_not_change_the_object_or_expand_text() {
    for schema in [QUDT_HASH, QUDT_SLASH] {
        let full = format!("{schema}hasQuantityKind");
        let flag = format!("{schema}isDeltaQuantity");
        for key in [KIND, &full, "a:QuantityKind", "kind"] {
            for mark in [MARK, &flag, "b:Quantity", "flag"] {
                for role in CONNECTOR_ROLES {
                    let doc = with(
                        with(base(schema), role, key, json!({"@id":"q:Pressure"})),
                        role,
                        mark,
                        json!(true),
                    );
                    assert_eq!(
                        terms(&loaded(&doc), role).1.as_deref(),
                        Some("PressureDifference")
                    );
                }
            }
        }
        for key in [TEXT, &format!("{S231}hasQuantityKind"), "s:Kind", "literal"] {
            for ty in ["xsd:string", "t:string", "text", &format!("{XSD}string")] {
                for value in [
                    json!("q:Pressure"),
                    json!({"@value":"q:Pressure"}),
                    json!({"@value":"q:Pressure","@type":ty}),
                ] {
                    let doc = with(base(schema), MEMBER, key, value);
                    assert_eq!(
                        terms(&loaded(&doc), MEMBER).1.as_deref(),
                        Some("q:Pressure")
                    );
                }
            }
        }
    }
    for ty in ["xsd:boolean", "t:boolean", "bool", &format!("{XSD}boolean")] {
        for value in [json!(true), json!("true"), json!("1")] {
            let doc = with(pressure(), PORT, MARK, json!({"@value":value,"@type":ty}));
            assert_eq!(
                terms(&loaded(&doc), PORT).1.as_deref(),
                Some("PressureDifference")
            );
        }
        for value in [json!(false), json!("false"), json!("0")] {
            refused(
                &with(pressure(), PORT, MARK, json!({"@value":value,"@type":ty})),
                NonSubsetConstruct,
            );
        }
    }
    refused(
        &with(pressure(), PORT, MARK, json!(false)),
        NonSubsetConstruct,
    );
    refused(
        &with(pressure(), PORT, KIND, json!({"@id":"pressure"})),
        RelativeIri,
    );
    for iri in [
        "http://qudt.org/vocab/quantitykind#Pressure",
        "urn:other:Pressure",
        "q:ThermodynamicTemperature",
        "q:TemperatureDifference",
        "q:Unknown",
    ] {
        let plain = with(pressure(), PORT, KIND, json!({"@id":iri}));
        assert_eq!(
            terms(&loaded(&plain), PORT).1,
            Some(iri.replacen("q:", Q, 1))
        );
        refused(&with(plain, PORT, MARK, json!(true)), NonSubsetConstruct);
    }
}

#[test]
fn literal_and_marker_grammars_are_closed_and_local() {
    for (key, doc, good, ty) in [
        (TEXT, base(QUDT_HASH), json!("Custom"), "string"),
        (MARK, pressure(), json!(true), "boolean"),
    ] {
        for bad in [
            Json::Null,
            json!(42),
            json!([good]),
            json!({}),
            json!({"@value":good,"@id":"urn:z"}),
            json!({"@value":good,"@language":"en"}),
            json!({"@value":good,"@type":format!("xsd:{ty}"),"@context":{"xsd":XSD}}),
            json!({"@value":good,"@type":format!("xsd:{ty}"),"extra":1}),
            json!({"@value":good,"@type":false}),
            json!({"@value":good,"@type":"xsd:integer"}),
            json!({"@value":good,"@type":format!("XSD:{ty}")}),
            json!({"@value":1,"@type":format!("xsd:{ty}")}),
        ] {
            refused(&with(doc.clone(), PORT, key, bad), MalformedDocument);
        }
        let mut spoof = with(
            doc.clone(),
            PORT,
            key,
            json!({"@value":good,"@type":format!("xsd:{ty}")}),
        );
        spoof["@context"]["xsd"] = json!("https://example.org/spoof#");
        refused(&spoof, MalformedDocument);
        spoof["@context"]["xsd"] = json!(XSD);
        loaded(&spoof);
        for role in [
            PARAMETER,
            MEMBER_PARAMETER,
            "http://example.org#U",
            "http://example.org#U.gai",
            ORPHAN,
        ] {
            loaded(&with(base(QUDT_HASH), role, key, json!([42])));
        }
        let invalid = with(doc, INTEGER_OUTPUT, key, good);
        let invalid = if key == MARK {
            with(invalid, INTEGER_OUTPUT, KIND, json!({"@id":"q:Pressure"}))
        } else {
            invalid
        };
        let errors = refusal(&invalid);
        assert_eq!(errors.len(), 1);
        assert_eq!(
            (errors[0].code, errors[0].subject.as_deref()),
            (MalformedDocument, Some(INTEGER_OUTPUT))
        );
    }
    for bad in [
        json!("true"),
        json!("1"),
        json!({"@value":true}),
        json!({"@value":"True","@type":"xsd:boolean"}),
    ] {
        refused(&with(pressure(), PORT, MARK, bad), MalformedDocument);
    }
    for bad in [
        json!(true),
        json!(""),
        json!("  "),
        json!(" X"),
        json!("X\u{200b}"),
        json!({"@id":"q:Pressure"}),
    ] {
        refused(&with(base(QUDT_HASH), PORT, TEXT, bad), MalformedDocument);
    }
    for doc in [
        base(QUDT_HASH),
        with(base(QUDT_HASH), PORT, TEXT, json!("Pressure")),
        with(
            base(QUDT_HASH),
            ROOT_INPUT,
            KIND,
            json!({"@id":"q:Pressure"}),
        ),
    ] {
        refused(&with(doc, PORT, MARK, json!(true)), MalformedDocument);
    }
}

#[test]
fn whole_terms_with_spaces_win_over_compaction() {
    let mut doc = pressure();
    doc["@context"]["delta flag"] = json!(format!("{QUDT_SLASH}isDeltaQuantity"));
    doc["@context"]["deltaflag"] = json!("urn:other");
    doc["@context"]["literal name"] = json!(format!("{S231}hasQuantityKind"));
    let doc = with(doc, PORT, "delta flag", json!(true));
    assert_eq!(
        terms(&loaded(&doc), PORT).1.as_deref(),
        Some("PressureDifference")
    );
    let mut doc = with(doc, MEMBER, "literal name", json!("Custom"));
    assert_eq!(terms(&loaded(&doc), MEMBER).1.as_deref(), Some("Custom"));
    doc["@context"]["delta flag"] = json!("urn:vendor:flag");
    doc["@context"]["deltaflag"] = json!(format!("{QUDT_SLASH}isDeltaQuantity"));
    assert_eq!(
        terms(&loaded(&doc), PORT).1.as_deref(),
        Some(format!("{Q}Pressure").as_str())
    );
}

#[test]
fn exact_quantity_terms_shadow_native_spelling_guesses_only_for_their_own_binding() {
    for (key, predicate, value, expected) in [
        (
            "delta flag",
            format!("{QUDT_SLASH}isDeltaQuantity"),
            json!(true),
            "PressureDifference",
        ),
        (
            "literal name",
            format!("{S231}hasQuantityKind"),
            json!("Custom"),
            "Custom",
        ),
        (
            "kind name",
            format!("{QUDT_HASH}hasQuantityKind"),
            json!({"@id":"q:Pressure"}),
            "http://qudt.org/vocab/quantitykind/Pressure",
        ),
    ] {
        for (alias, native) in [
            (key, "quantity"),
            (key, "unit"),
            ("display Unit", "displayUnit"),
            ("unit", "unit"),
        ] {
            let mut doc = if key == "delta flag" {
                pressure()
            } else {
                base(QUDT_HASH)
            };
            doc["@context"][alias.replace(' ', "")] = json!(format!("{S231}{native}"));
            doc["@context"][alias] = json!(predicate);
            for role in [PARAMETER, ORPHAN] {
                doc = with(doc, role, alias, json!([42]));
            }
            let doc = with(doc, PORT, alias, value.clone());
            let graph = loaded(&doc);
            assert_eq!(terms(&graph, PORT), (None, Some(expected.into()), None));
            let sources: Vec<_> = graph
                .signals
                .iter()
                .flatten()
                .filter(|end| end.iri.as_ref() == PORT)
                .flat_map(|end| &end.declarations)
                .filter(|d| d.key.as_ref() == alias)
                .collect();
            assert_eq!(sources.len(), 1);
            assert_eq!(sources[0].token.as_ref(), value.to_string());
        }
    }
    for binding in ["urn:vendor:label", "http://qudt.org/schema/qudt/other"] {
        let mut doc = pressure();
        doc["@context"]["delta flag"] = json!(binding);
        doc["@context"]["deltaflag"] = json!(format!("{S231}quantity"));
        refused(
            &with(doc, PORT, "delta flag", json!(true)),
            MalformedDocument,
        );
    }
}

#[test]
fn unbound_unicode_prefixes_refuse_but_declared_foreign_prefixes_stay_opaque() {
    for key in [
        "ſ231:hasQuantityKind",
        "ſ231:isDeltaQuantity",
        "ſ231:ISDELTAQUANTITY",
        "ſ231:hasQuantityKind",
    ] {
        let mut doc = with(pressure(), PORT, key, json!(true));
        refused(&doc, MalformedDocument);
        doc["@context"]["ſ231"] = json!("urn:vendor:");
        assert_eq!(terms(&loaded(&doc), PORT).1, Some(format!("{Q}Pressure")));
    }
    let mut split = pressure();
    split["@context"]["ſ231"] = json!(format!("{S231}isDelta"));
    refused(
        &with(split.clone(), PORT, "ſ231:Quantity", json!(true)),
        MalformedDocument,
    );
    split["@context"]["ſ231"] = json!(format!("{QUDT_SLASH}isDelta"));
    assert_eq!(
        terms(
            &loaded(&with(split, PORT, "ſ231:Quantity", json!(true))),
            PORT
        )
        .1
        .as_deref(),
        Some("PressureDifference")
    );
}

#[test]
fn long_joined_quantity_misspellings_do_not_spend_the_expansion_budget() {
    let mut doc = pressure();
    doc["@context"]["long"] = json!(format!("{QUDT_SLASH}{}isDelta", ".".repeat(1 << 20)));
    for n in 1..=12 {
        doc = with(
            doc,
            PORT,
            &format!("long:Quantity{}", ";".repeat(n)),
            json!(true),
        );
    }
    let errors = refusal(&doc);
    assert_eq!(errors.len(), 12);
    assert!(
        errors
            .iter()
            .all(|e| e.code == MalformedDocument && e.subject.as_deref() == Some(PORT))
    );
}

#[test]
fn unread_reserved_claims_never_silently_leave_plain_pressure() {
    let mut base = pressure();
    base["@context"]["ash"] = json!(S231);
    base["@context"]["miss"] = json!("http:/qudt.org/schema/qudt/isDelta");
    base["@context"]["bad"] = json!(format!("{QUDT_SLASH}isDeltaQuantity."));
    for (code, key) in [
        (MalformedDocument, "isDeltaQuantity"),
        (MalformedDocument, "HASQUANTITYKIND"),
        (MalformedDocument, "qudt:isDeltaQuantity."),
        (MalformedDocument, "qudt:_hasQuantityKind;"),
        (MalformedDocument, "b:Quantity."),
        (MalformedDocument, "bad"),
        (MalformedDocument, "S231:isDeltaQuantity"),
        (MalformedDocument, "ash:isDeltaQuantity"),
        (MalformedDocument, "s231:ISDELTAQUANTITY"),
        (
            MalformedDocument,
            "http://data.ashrae.org/S231#isDeltaQuantity",
        ),
        (MalformedDocument, "@isDeltaQuantity"),
        (MalformedDocument, "<qudt:hasQuantityKind>"),
        (
            VocabularyNamespaceMismatch,
            "http:/qudt.org/schema/qudt/isDeltaQuantity",
        ),
        (VocabularyNamespaceMismatch, "miss:Quantity"),
        (
            VocabularyNamespaceMismatch,
            "//data.ashrae.org/S231#hasQuantityKind",
        ),
        (
            VocabularyNamespaceMismatch,
            "https://data.ashrae.org/S231#isDeltaQuantity",
        ),
    ] {
        let errors = refusal(&with(base.clone(), PORT, key, json!(true)));
        assert_eq!(
            errors,
            [oce_diag::Diagnostic::error(
                code,
                format!("property `{key}` must spell a quantity predicate in its schema namespace")
            )
            .with_subject(PORT)],
            "{key}"
        );
        for role in [PARAMETER, ORPHAN] {
            loaded(&with(base.clone(), role, key, json!(true)));
        }
    }
    for key in [
        "urn:vendor:isDeltaQuantity.",
        "http:/vendor.org/schema/qudt/isDeltaQuantity",
        "qudt:isDelta.Quantity",
        "http://qudt.org/schema/qudt/v2/isDeltaQuantity",
    ] {
        let doc = with(base.clone(), PORT, key, json!(true));
        assert_eq!(terms(&loaded(&doc), PORT).1, Some(format!("{Q}Pressure")));
    }
}

#[test]
fn reserved_misspellings_do_not_claim_other_namespaces() {
    let mut unbound = with(base(QUDT_HASH), PORT, "kind", json!({"@id":"q:Pressure"}));
    unbound["@context"].as_object_mut().unwrap().remove("qudt");
    refused(&with(unbound, PORT, MARK, json!(true)), MalformedDocument);
    for key in [
        "qudt::isDeltaQuantity",
        "S231::hasQuantityKind",
        "qudt:isdeltaquantity",
        "S231:hasQuantity\u{212a}ind",
        "qudt:isDelta\u{200b}Quantity",
        "S231: hasQuantityKind",
        "QUDT:isDeltaQuantity",
    ] {
        refused(&with(pressure(), PORT, key, json!(true)), MalformedDocument);
    }
    for key in [
        "https://data.ashrae.org/S231#hasQuantityKind",
        "http://qudt.org/vocab/unit#isDeltaQuantity",
        "https://qudt.org/schema/qudt/isDeltaQuantity",
        "http://qudt.org/vocab/quantitykind/isDeltaQuantity",
    ] {
        refused(
            &with(pressure(), PORT, key, json!(true)),
            VocabularyNamespaceMismatch,
        );
    }
    for key in [
        "urn:x:hasQuantityKind",
        "https://example.org/isDeltaQuantity",
        "S231:hasQuantity",
        "qudt:isDeltaQuantities",
    ] {
        loaded(&with(pressure(), PORT, key, json!(42)));
    }
}

fn raw(members: &str) -> Vec<u8> {
    with(base(QUDT_HASH), PORT, "placeholder", json!(0))
        .to_string()
        .replace("\"placeholder\":0", members)
        .into_bytes()
}

#[test]
fn repeated_members_are_parse_errors_but_alias_collisions_are_import_errors_in_either_order() {
    for (a, b) in [
        (r#""S231:quantity":null"#, r#""literal":"X""#),
        (
            r#""S231:quantity":null"#,
            r#""kind":{"@id":"relative"},"flag":false"#,
        ),
        (r#""S231:quantity":"X""#, r#""S231:hasQuantityKind":"X""#),
        (r#""literal":"X""#, r#""S231:hasQuantityKind":"X""#),
        (r#""kind":{"@id":"q:Pressure"}"#, r#""literal":"X""#),
        (
            r#""kind":{"@id":"q:Pressure"}"#,
            r#""qudt:hasQuantityKind":{"@id":"q:Pressure"}"#,
        ),
        (
            r#""kind":{"@id":"q:Pressure"},"flag":true"#,
            r#""qudt:isDeltaQuantity":true"#,
        ),
    ] {
        for pair in [format!("{a},{b}"), format!("{b},{a}")] {
            let bytes = raw(&pair);
            parse_document(&bytes).unwrap();
            let Err(CxfError::Validation {
                diagnostics: errors,
                ..
            }) = import_cxf(&bytes, &Default::default())
            else {
                panic!("{pair}")
            };
            assert_eq!(errors.len(), 1);
            assert_eq!(
                (errors[0].code, errors[0].subject.as_deref()),
                (MalformedDocument, Some(PORT))
            );
        }
    }
    for member in [
        r#""literal":"X""#,
        r#""flag":true"#,
        r#""S231:hasQuantityKind":"X""#,
    ] {
        let bytes = raw(&format!("{member},{member}"));
        let Err(CxfError::Validation {
            diagnostics: errors,
            ..
        }) = parse_document(&bytes)
        else {
            panic!("{member}")
        };
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, MalformedDocument);
        let Err(CxfError::Validation {
            diagnostics: imported,
            ..
        }) = import_cxf(&bytes, &Default::default())
        else {
            panic!("{member}")
        };
        assert_eq!(imported, errors);
    }
}

#[test]
fn dto_keeps_members_but_signal_evidence_keeps_exact_tokens_once() {
    let kind = r#"{ "@id" : "q:Press\u0075re" }"#;
    let flag = r#"{ "@value" : "\u0031", "@type":"bool" }"#;
    let text = r#"{ "@value" : "C\u0075stom" }"#;
    for (members, expected) in [
        (
            format!(r#""flag":{flag},"kind":{kind}"#),
            vec![
                ("isDeltaQuantity", "flag", flag),
                ("quantity", "kind", kind),
            ],
        ),
        (
            format!(r#""literal":{text}"#),
            vec![("quantity", "literal", text)],
        ),
    ] {
        let bytes = raw(&members);
        let dto = parse_document(&bytes).unwrap();
        let round = parse_document(&write_document(&dto).unwrap()).unwrap();
        for (_, key, token) in &expected {
            for doc in [&dto, &round] {
                let node = doc.graph.iter().find(|n| n.id == PORT).unwrap();
                assert_eq!(
                    node.other.get(key).unwrap().to_value().unwrap(),
                    serde_json::from_str::<Json>(token).unwrap()
                );
                assert!(node.quantity.is_none());
            }
        }
        let (graph, _) = import_cxf(&bytes, &Default::default()).unwrap();
        let actual: Vec<_> = graph
            .signals
            .iter()
            .flatten()
            .flat_map(|end| {
                end.declarations.iter().map(|d| {
                    assert_eq!(end.iri.as_ref(), PORT);
                    (d.field, d.key.as_ref(), d.token.as_ref())
                })
            })
            .collect();
        assert_eq!(actual, expected);
    }
}
