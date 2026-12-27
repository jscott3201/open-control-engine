//! An S231-namespace typing token, a `@type` value or an `isOfDataType` reference on any node, must
//! name a term of the S231 vocabulary the engine reads: a CXF-Core class or data type, a term the
//! engine writes, a registered CDL block class or a CDL or G36 enumeration type, each by its full
//! path (GitHub #620; owner rulings of 2026-11-12). Anything else is refused as
//! `malformed-document`, subject the node, by the expansion pass. Every `https:`-spelled S231 typing
//! token is refused as `vocabulary-namespace-mismatch`.
//!
//! Before #620 a composite never read its `@type`, a connector declaring `isOfDataType` never read
//! its own, and a parameter or any other node read none, so a misspelt S231 type there loaded; an
//! `isOfDataType` naming a CDL enumeration was matched by its last dotted segment alone.
//!
//! Every refusal is pinned as the complete diagnostic list, stated by hand.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

mod listing_owners;

const S231_NS: &str = "http://data.ashrae.org/S231#";
const ROOT: &str = "http://example.org#R";
const SUB: &str = "http://example.org#R.sub";
const CON: &str = "http://example.org#R.con";
const K: &str = "http://example.org#R.con.k";
const Y: &str = "http://example.org#R.con.y";
const ORPHAN: &str = "http://example.org#R.note";
const CONSTANT: &str = "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant";

/// The 39 vocabulary terms, as the engine's table holds them (its pin tests tie them to
/// CXF-Core); stated again here as the document-level contract. The last six are the other
/// `DataType`/`Datatype` ending of CXF-Core's data-type classes, which it spells both ways.
const TERMS: [&str; 39] = [
    "AnalogDataType",
    "AnalogInput",
    "AnalogOutput",
    "Block",
    "BooleanDataType",
    "CompositeBlock",
    "Connector",
    "Constant",
    "DataType",
    "ElementaryBlock",
    "EnumerationDatatype",
    "ExtensionBlock",
    "InputConnector",
    "IntegerDataType",
    "IntegerInput",
    "IntegerOutput",
    "OutputConnector",
    "Package",
    "Parameter",
    "RealDatatype",
    "RealInput",
    "RealOutput",
    "StringDatatype",
    "Boolean",
    "BooleanInput",
    "BooleanOutput",
    "Datatype",
    "EnumerationType",
    "Integer",
    "Real",
    "String",
    "StringInput",
    "StringOutput",
    "AnalogDatatype",
    "BooleanDatatype",
    "EnumerationDataType",
    "IntegerDatatype",
    "RealDataType",
    "StringDataType",
];

/// A root holding a nested composite that holds a `Constant`, plus an orphan node, under
/// `context`.
fn document(context: Json) -> Json {
    json!({
        "@context": context,
        "@graph": [
            { "@id": ROOT, "@type": "S231:Block", "S231:containsBlock": { "@id": SUB } },
            { "@id": SUB, "@type": "S231:Block", "S231:containsBlock": { "@id": CON } },
            {
                "@id": CON,
                "@type": CONSTANT,
                "S231:hasParameter": { "@id": K },
                "S231:hasOutput": { "@id": Y }
            },
            { "@id": K, "@type": "S231:Parameter", "S231:value": 1.0 },
            {
                "@id": Y,
                "@type": "S231:RealOutput",
                "S231:isOfDataType": { "@id": "S231:Real" }
            },
            { "@id": ORPHAN, "@type": "S231:Parameter" }
        ]
    })
}

fn base() -> Json {
    document(json!({ "S231": S231_NS }))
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

fn loads(doc: &Json) -> usize {
    import(doc).unwrap_or_else(|e| panic!("expected a load: {e:?}"))
}

fn refusal(doc: &Json) -> Vec<Diagnostic> {
    match import(doc) {
        Err(CxfError::Validation {
            diagnostics: diags, ..
        }) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// `text` as a message quotes an identifier: whole up to 512 bytes, otherwise cut on a character boundary
/// and marked `…` (`oce_cxf`'s excerpt rule, restated).
fn excerpt(text: &str) -> String {
    if text.len() <= 512 {
        return text.to_owned();
    }
    let mut end = 509;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// The refusal of `token` (as expanded) in `slot` on `owner`, naming `term`, each quoted as an
/// excerpt.
fn unknown(owner: &str, slot: &str, token: &str, term: &str) -> Diagnostic {
    let (quoted, term) = (excerpt(token), excerpt(term));
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "{slot} `{quoted}` on node `{owner}` names `{term}`, which is no term of the S231 \
             vocabulary the engine reads (a CXF-Core class or data type, a term the engine writes, \
             a registered CDL block class, or a CDL or G36 enumeration type by its full path)"
        ),
    )
    .with_subject(owner)
}

#[test]
fn every_vocabulary_term_class_and_enumeration_has_a_typing_slot() {
    assert_eq!(loads(&base()), 1);
    // No listing constrains this node. Enumeration members use their enumeration as @type.
    let classes = oce_blocks::catalog()
        .iter()
        .filter(|entry| entry.class_path.starts_with("CDL."))
        .map(|entry| format!("Buildings.Controls.OBC.{}", entry.class_path));
    let enumerations = oce_model::enumeration_classes()
        .iter()
        .map(|row| row.qualified_path.to_owned());
    let terms: Vec<String> = TERMS
        .iter()
        .map(|term| (*term).to_owned())
        .chain(classes)
        .chain(enumerations)
        .collect();
    assert_eq!(terms.len(), 39 + 133 + 18);
    for term in &terms {
        let primitive = matches!(term.as_str(), "Real" | "Integer" | "Boolean" | "String");
        let enumeration = oce_model::enumeration_classes()
            .iter()
            .any(|row| row.qualified_path == term);
        for key in ["@type", "S231:isOfDataType"] {
            let value = if key == "@type" {
                json!(format!("S231:{term}"))
            } else {
                json!({ "@id": format!("S231:{term}") })
            };
            let doc = with(base(), ORPHAN, key, value);
            if (key == "@type" && primitive) || (key != "@type" && !primitive && !enumeration) {
                assert_eq!(
                    refusal(&doc),
                    [wrong(
                        ORPHAN,
                        key,
                        term,
                        if primitive {
                            "a node type"
                        } else {
                            "a data type"
                        }
                    )]
                );
            } else if term != "ExtensionBlock" {
                assert_eq!(loads(&doc), 1, "{key} {term}");
            }
        }
    }
}

fn wrong(id: &str, slot: &str, term: &str, expected: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!("{slot} `{S231_NS}{term}` must name {expected}"),
    )
    .with_subject(excerpt(id))
}

#[test]
fn listed_types_are_checked_after_expansion_even_when_datatype_is_explicit() {
    for (id, term, expected) in [
        (ROOT, "Parameter", "a block"),
        (SUB, "Connector", "a block"),
        (CON, "EnumerationType", "a block"),
        (K, "Block", "a parameter or constant"),
        (K, "RealOutput", "a parameter or constant"),
        (Y, "Parameter", "an output connector"),
        (Y, "RealInput", "an output connector"),
        (Y, "InputConnector", "an output connector"),
        (
            Y,
            "Buildings.Controls.OBC.CDL.Types.ZeroTime",
            "an output connector",
        ),
    ] {
        let doc = document(json!({"S231":S231_NS, "alias":format!("{S231_NS}{term}")}));
        assert_eq!(
            refusal(&with(doc, id, "@type", json!(["alias"]))),
            [wrong(id, "@type", term, expected)]
        );
    }
    for term in ["Connector", "OutputConnector", "BooleanOutput"] {
        assert_eq!(
            loads(&with(base(), Y, "@type", json!(format!("S231:{term}")))),
            1
        );
    }
}

#[test]
fn derived_members_follow_the_signature_not_a_uniform_instance_role() {
    let mut doc: Json = serde_json::from_str(include_str!(
        "fixtures/composite_contract/accepted/mixed_member_interface.jsonld"
    ))
    .unwrap();
    assert_eq!(loads(&doc), 3);
    doc["@graph"].as_array_mut().unwrap().push(json!({
        "@id":"http://example.org#cc.mixed_member_interface.gain.u",
        "@type":"S231:RealInput", "S231:isOfDataType":{"@id":"S231:Real"}
    }));
    assert_eq!(loads(&doc), 3);
    for (suffix, term, expected) in [
        ("con.y", "RealInput", "an output connector"),
        ("con.k", "Block", "a parameter or constant"),
        ("gain.u", "RealOutput", "an input connector"),
    ] {
        let id = format!("http://example.org#cc.mixed_member_interface.{suffix}");
        assert_eq!(
            refusal(&with(
                doc.clone(),
                &id,
                "@type",
                json!(format!("S231:{term}"))
            )),
            [wrong(&id, "@type", term, expected)]
        );
    }
}

#[test]
fn repeated_listings_report_once_in_full_identity_order_despite_equal_excerpts() {
    let stem = format!("urn:{}", "p".repeat(600));
    let (a, z) = (format!("{stem}a"), format!("{stem}z"));
    let mut doc = base();
    doc["@graph"][0]["S231:hasInput"] = Json::Array((0..2048).map(|_| json!({"@id":z})).collect());
    doc["@graph"][0]["S231:hasConstant"] = json!({"@id":a});
    doc["@graph"].as_array_mut().unwrap().extend([
        json!({"@id":z, "@type":"S231:BooleanOutput"}),
        json!({"@id":a, "@type":"S231:RealInput"}),
    ]);
    let expected = [
        wrong(&a, "@type", "RealInput", "a parameter or constant"),
        wrong(&z, "@type", "BooleanOutput", "an input connector"),
    ];
    assert_eq!(refusal(&doc), expected);
    doc["@graph"].as_array_mut().unwrap().reverse();
    assert_eq!(refusal(&doc), expected);
}

#[test]
fn inactive_listings_still_require_the_right_category_and_direction() {
    for text in [
        include_str!(
            "fixtures/composite_contract/accepted/inactive_parameter_member_grounding.jsonld"
        ),
        include_str!(
            "fixtures/composite_contract/accepted/inactive_parameter_declaration_grounding.jsonld"
        ),
    ] {
        let mut doc: Json = serde_json::from_str(text).unwrap();
        let child = &mut doc["@graph"][2];
        child.as_object_mut().unwrap().remove("S231:hasParameter");
        let k = "http://example.org#cc.inactive_parameter_member_grounding.con.k";
        child["S231:hasInput"] = json!({"@id":k});
        assert_eq!(
            refusal(&doc),
            [wrong(k, "@type", "Parameter", "an input connector")]
        );
        let port = "urn:test:inactive";
        doc["@graph"][2]["S231:hasInput"] = json!({"@id":port});
        doc["@graph"].as_array_mut().unwrap().push(json!({"@id":port,"@type":"S231:BooleanOutput","S231:isOfDataType":{"@id":"S231:Boolean"}}));
        assert_eq!(
            refusal(&doc),
            [wrong(port, "@type", "BooleanOutput", "an input connector")]
        );
    }
}

#[test]
fn connector_inference_requires_an_exact_expanded_type() {
    let mut doc = document(json!({"S231":S231_NS,"alias":format!("{S231_NS}RealOutput")}));
    doc["@graph"][4]
        .as_object_mut()
        .unwrap()
        .remove("S231:isOfDataType");
    assert_eq!(loads(&with(doc.clone(), Y, "@type", json!("alias"))), 1);
    for token in [
        "urn:x#RealOutput",
        "urn:x#RealStuff",
        "urn:x/BooleanInput",
        "urn:x:IntegerOutput",
        "urn:x#AnalogInput",
        "S231:Connector",
    ] {
        assert_eq!(
            refusal(&with(doc.clone(), Y, "@type", json!(token))),
            [Diagnostic::error(
                DiagCode::MalformedDocument,
                "connector lacks a recognized data type"
            )
            .with_subject(Y)]
        );
    }
}

#[test]
fn a_term_outside_the_vocabulary_is_refused_on_every_role() {
    // (node, slot, token as written, term). Before: each loaded, but the two data types with no
    // last-segment match (`unresolved-reference`). Invisible characters are refused before this
    // check (`resolve_typing_controls.rs`), and an unregistered CDL class is `class-not-found`
    // (below).
    let full = |term: &str| format!("{S231_NS}{term}");
    let cases = [
        (
            ROOT,
            "@type",
            "S231:ExtensonBlock".to_owned(),
            "ExtensonBlock",
        ),
        (ROOT, "@type", "S231:block".to_owned(), "block"),
        (ROOT, "@type", full("Blok"), "Blok"),
        (
            SUB,
            "@type",
            "S231:CompositBlock".to_owned(),
            "CompositBlock",
        ),
        (Y, "@type", "S231:RealOutptu".to_owned(), "RealOutptu"),
        (K, "@type", "S231:Paramter".to_owned(), "Paramter"),
        (ORPHAN, "@type", "S231:Foo".to_owned(), "Foo"),
        (Y, "S231:isOfDataType", "S231:Reals".to_owned(), "Reals"),
        // An enumeration by its last segment, or by a path no row has: matched by full path now.
        (
            K,
            "S231:isOfDataType",
            "S231:ZeroTime".to_owned(),
            "ZeroTime",
        ),
        (
            K,
            "S231:isOfDataType",
            "S231:Buildings.Controls.OBC.CDL.Typos.ZeroTime".to_owned(),
            "Buildings.Controls.OBC.CDL.Typos.ZeroTime",
        ),
        // The G36 fixture's old spelling: a compact prefix glued to a full IRI.
        (
            K,
            "S231:isOfDataType",
            "S231:http://example.org#Buildings.Controls.OBC.CDL.Types.SimpleController".to_owned(),
            "http://example.org#Buildings.Controls.OBC.CDL.Types.SimpleController",
        ),
    ];
    for (node, slot, token, term) in cases {
        let value = if slot == "@type" {
            json!(token)
        } else {
            json!({ "@id": token })
        };
        let key = if slot == "@type" {
            "@type"
        } else {
            "S231:isOfDataType"
        };
        let quoted = token
            .strip_prefix("S231:")
            .map_or_else(|| token.clone(), &full);
        assert_eq!(
            refusal(&with(base(), node, key, value)),
            vec![unknown(node, slot, &quoted, term)],
            "{node} {slot} {token:?}"
        );
    }
}

#[test]
fn an_s231_spelled_cdl_class_the_registry_lacks_is_class_not_found_as_in_any_spelling() {
    // Before, a leaf typed so was `class-not-found` in either spelling, and a composite loaded.
    // Now a leaf in the S231 or the `ex:` spelling reads the same, and so does a composite typed
    // with the S231 spelling, whose class is never read otherwise.
    for (node, token) in [
        (
            CON,
            "S231:Buildings.Controls.OBC.CDL.Reals.Sources.Constantt".to_owned(),
        ),
        (
            SUB,
            "S231:Buildings.Controls.OBC.CDL.Reals.Sources.Constantt".to_owned(),
        ),
        (CON, format!("{CONSTANT}t")),
    ] {
        assert_eq!(
            refusal(&with(base(), node, "@type", json!(token))),
            vec![
                Diagnostic::error(
                    DiagCode::ClassNotFound,
                    "no registered block class for `CDL.Reals.Sources.Constantt`",
                )
                .with_subject(node)
            ],
            "{node} {token}"
        );
    }
    // A CDL enumeration path is no block class: a typo there is the vocabulary's refusal.
    let token = "S231:Buildings.Controls.OBC.CDL.Types.ZeroTim";
    assert_eq!(
        refusal(&with(base(), ORPHAN, "@type", json!(token))),
        vec![unknown(
            ORPHAN,
            "@type",
            &format!("{S231_NS}Buildings.Controls.OBC.CDL.Types.ZeroTim"),
            "Buildings.Controls.OBC.CDL.Types.ZeroTim"
        )]
    );
}

#[test]
fn the_term_is_read_through_the_document_s_own_bindings() {
    // No `S231` binding: a compact `S231:` term is read in the S231 namespace, as written.
    let unbound = with(document(json!({})), ROOT, "@type", json!("S231:Blok"));
    assert_eq!(
        refusal(&unbound),
        vec![unknown(ROOT, "@type", "S231:Blok", "Blok")]
    );
    // Another prefix bound to the namespace, and a declared term that expands into it.
    let context = json!({ "S231": S231_NS, "s231": S231_NS, "Bad": format!("{S231_NS}Blok") });
    for token in ["s231:Blok", "Bad"] {
        let doc = with(document(context.clone()), ROOT, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            vec![unknown(ROOT, "@type", &format!("{S231_NS}Blok"), "Blok")],
            "{token}"
        );
    }
    // Inner whitespace keeps the token from expanding; it is still read in the namespace.
    let doc = with(base(), ROOT, "@type", json!("S231:Extension Block"));
    assert_eq!(
        refusal(&doc),
        vec![unknown(
            ROOT,
            "@type",
            "S231:Extension Block",
            "Extension Block"
        )]
    );
}

#[test]
fn a_token_in_another_namespace_is_left_to_the_readers() {
    // A composite's class in another namespace is not judged here (a follow-up issue covers it);
    // a leaf's is still the registry's (`class-not-found`).
    assert_eq!(
        loads(&with(
            base(),
            ROOT,
            "@type",
            json!("http://example.org#Blok")
        )),
        1
    );
    let diags = refusal(&with(base(), CON, "@type", json!(format!("{CONSTANT}t"))));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::ClassNotFound);
    // An enumeration IRI in another namespace is still matched by its last segment (a follow-up
    // issue covers it): this one names a G36 class with a typo in its package and loads.
    let doc = with(
        base(),
        ORPHAN,
        "S231:isOfDataType",
        json!({ "@id": "http://example.org#Buildings.Controls.OBC.CDL.Typos.ZeroTime" }),
    );
    assert_eq!(loads(&doc), 1);
}

#[test]
fn every_https_spelled_typing_token_is_a_namespace_mismatch() {
    // Before, only the `https:` extension block was refused; any other term loaded, read by its
    // trailing term.
    let mismatch = |owner: &str, slot: &str, token: &str, namespace: &str, term: &str| {
        Diagnostic::error(
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "{slot} `{token}` on node `{owner}` is in `{namespace}`; the S231 vocabulary is \
                 read only in `{S231_NS}`; write it as `S231:{term}`"
            ),
        )
        .with_subject(owner)
    };
    let cases = [
        (
            ROOT,
            "@type",
            "https://data.ashrae.org/S231#Block",
            "https://data.ashrae.org/S231#",
            "Block",
        ),
        (
            Y,
            "@type",
            "https://data.ashrae.org/S231P#RealOutput",
            "https://data.ashrae.org/S231P#",
            "RealOutput",
        ),
        (
            Y,
            "S231:isOfDataType",
            "https://data.ashrae.org/S231#Real",
            "https://data.ashrae.org/S231#",
            "Real",
        ),
        (
            ORPHAN,
            "@type",
            "https://data.ashrae.org/S231#Blok",
            "https://data.ashrae.org/S231#",
            "Blok",
        ),
    ];
    for (node, slot, token, namespace, term) in cases {
        let key = if slot == "@type" {
            "@type"
        } else {
            "S231:isOfDataType"
        };
        let value = if slot == "@type" {
            json!(token)
        } else {
            json!({ "@id": token })
        };
        assert_eq!(
            refusal(&with(base(), node, key, value)),
            vec![mismatch(node, slot, token, namespace, term)],
            "{token}"
        );
    }
    // The extension block keeps its own message.
    let token = "https://data.ashrae.org/S231#ExtensionBlock";
    assert_eq!(
        refusal(&with(base(), ROOT, "@type", json!(token))),
        vec![
            Diagnostic::error(
                DiagCode::VocabularyNamespaceMismatch,
                format!(
                    "@type `{token}` on node `{ROOT}` names the class `ExtensionBlock` in \
                     `https://data.ashrae.org/S231#`; the S231 vocabulary is read only in \
                     `{S231_NS}`; write it as `S231:ExtensionBlock`"
                ),
            )
            .with_subject(ROOT)
        ]
    );
}

#[test]
fn the_earlier_typing_checks_still_come_first_and_alone() {
    // The retired namespace, refused as before.
    let token = "http://data.ashrae.org/S231P#Blok";
    assert_eq!(
        refusal(&with(base(), ROOT, "@type", json!(token))),
        vec![
            Diagnostic::error(
                DiagCode::VocabularyNamespaceMismatch,
                format!(
                    "@type `{token}` on node `{ROOT}` is in `http://data.ashrae.org/S231P#`; the \
                     S231 vocabulary is read only in `{S231_NS}`"
                ),
            )
            .with_subject(ROOT)
        ]
    );
    // A whitespace near miss (GitHub #619) keeps its own refusal, which names the term as written.
    assert_eq!(
        refusal(&with(base(), ROOT, "@type", json!("S231:Blok "))),
        vec![
            Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "@type \"S231:Blok \" on node `{ROOT}` carries surrounding whitespace; without \
                     it, it names `Blok` in `{S231_NS}`; write it as `S231:Blok`"
                ),
            )
            .with_subject(ROOT)
        ]
    );
}

#[test]
fn a_long_term_is_quoted_as_an_excerpt() {
    let term = format!("{}{}", "B".repeat(70), "k".repeat(1 << 20));
    let doc = with(base(), ROOT, "@type", json!(format!("S231:{term}")));
    let expected = unknown(ROOT, "@type", &format!("{S231_NS}{term}"), &term);
    assert_eq!(refusal(&doc), vec![expected.clone()]);
    // Each identifier fits 512 bytes including the marker.
    assert!(expected.message.len() < 1400, "{}", expected.message.len());
    assert!(expected.message.contains(&format!("`{}…`", &term[..509])));
}

#[test]
fn every_refusal_in_a_document_is_reported_in_a_stable_order() {
    let mut doc = with(base(), ROOT, "@type", json!("S231:Blok"));
    doc = with(doc, K, "@type", json!("S231:Paramter"));
    doc = with(doc, Y, "S231:isOfDataType", json!({ "@id": "S231:Reals" }));
    doc = with(doc, ORPHAN, "@type", json!(["S231:Parameter", "S231:Foo"]));
    let first = refusal(&doc);
    let mut expected = vec![
        unknown(ROOT, "@type", &format!("{S231_NS}Blok"), "Blok"),
        unknown(K, "@type", &format!("{S231_NS}Paramter"), "Paramter"),
        unknown(Y, "S231:isOfDataType", &format!("{S231_NS}Reals"), "Reals"),
        unknown(ORPHAN, "@type", &format!("{S231_NS}Foo"), "Foo"),
    ];
    let order = |a: &Diagnostic, b: &Diagnostic| {
        (a.subject.as_deref(), &a.message).cmp(&(b.subject.as_deref(), &b.message))
    };
    expected.sort_by(order);
    let mut sorted = first.clone();
    sorted.sort_by(order);
    assert_eq!(sorted, expected);
    for _ in 0..8 {
        assert_eq!(refusal(&doc), first);
    }
}
