//! A key one edit from a modeled property, and a malformed key, are refused by both CXF readers
//! (issue #691, owner ruling of 2026-11-28; issue #830, owner rulings of 2026-12-01). This is the
//! twin of the engine's `resolve_unread_modeled_keys.rs` and `resolve_malformed_property_keys.rs`:
//! each probe is put to the importer and, through the facade, to the engine, so the two are held
//! to one verdict.
//!
//! The importer's `@context` is closed and it reads compact keys only, so it refuses each of
//! these keys by construction, as `unknown-key` naming the key on the node. The engine reads any
//! prefix map and any key that expands to a modeled property, and used to leave a key one edit
//! from one in its pass-through map, so the document loaded without the unit or the bound it
//! wrote:
//!
//! | Key | Engine | Importer |
//! | --- | --- | --- |
//! | one carrying a `Cf` or `Cc` character | `malformed-document` | `unknown-key` |
//! | a modeled key in another letter case, anywhere in its expansion | `malformed-document` | `unknown-key` |
//! | a modeled name with no prefix | `malformed-document` | `unknown-key` |
//! | a modeled term in a near miss of the S231 namespace, an empty path segment among the edits | `vocabulary-namespace-mismatch` | `unknown-key` |
//! | `hasUnit` in a near miss of a QUDT namespace, in any letter case | `vocabulary-namespace-mismatch` | `unknown-key` |
//! | a key with an empty prefix, whatever follows it | `malformed-document` | `unknown-key` |
//! | a doubled colon after `S231`, `qudt` or a bound prefix | `malformed-document` | `unknown-key` |
//! | whitespace inside a key that is, without it, one of the above or a modeled key | `malformed-document` | `unknown-key` |
//!
//! The codes differ, each reader's own. What is held here is the verdict: neither reader takes
//! a document the other refuses for this reason.

use oce_api::{DiagCode, Engine};
use oce_author::{ImportError, ImportErrorKind, ImportOptions, import_cxf};
use serde_json::{Value as Json, json};

use crate::expected_error::{Expected, expected};
use crate::support::fixture;

/// Every node kind of the every-element sequence: two boundaries, a sequence parameter and a
/// block parameter, a block port, the root composite and a block instance.
const NODES: [&str; 7] = [
    "urn:oce:author:every_element.TSupSet",
    "urn:oce:author:every_element.yGain1",
    "urn:oce:author:every_element.kGain",
    "urn:oce:author:every_element.conPID.yMin",
    "urn:oce:author:every_element.conPID.u_m",
    "urn:oce:author:every_element",
    "urn:oce:author:every_element.conPID",
];

/// A boundary, where both readers read a unit.
const BOUNDARY: &str = NODES[0];

/// The every-element golden, as emitted.
fn document() -> Json {
    let text = std::fs::read_to_string(fixture("emit/every_element.cxf.json")).expect("golden");
    serde_json::from_str(&text).expect("golden parses")
}

/// `doc` with `key`, as written, set to `value` on the node `id`.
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

/// The importer's refusal of `doc`.
fn importer_refusal(doc: &Json) -> ImportError {
    let bytes = serde_json::to_vec(doc).expect("serialize");
    match import_cxf(&bytes, &ImportOptions::new()) {
        Err(error) => error,
        Ok(_) => panic!("expected a refusal, but it imported"),
    }
}

fn unknown_key(subject: &str, key: &str) -> Expected<ImportError> {
    expected!(ImportError {
        subject: subject.to_owned(),
        kind: expected!(ImportErrorKind::UnknownKey {
            key: key
                .replace('\u{200B}', "\\u{200B}")
                .replace('\u{AD}', "\\u{00AD}")
                .replace('\u{7}', "\\u{0007}"),
        }),
    })
}

/// Every error of the engine's refusal of `doc`, as `(code, subject)`; it must refuse.
fn engine_refusal(doc: &Json) -> Vec<(DiagCode, Option<String>)> {
    let mut engine = Engine::new();
    let error = engine
        .load_cxf(&serde_json::to_vec(doc).expect("serialize"))
        .expect_err("the engine refuses it");
    error
        .all_diagnostics()
        .filter(|d| d.is_error())
        .map(|d| (d.code, d.subject.as_deref().map(str::to_owned)))
        .collect()
}

/// `(the key, the engine's code)`: the issue's repro table and the rows its review added, then
/// one more of each class, then the combined near misses and the malformed keys of issue #830.
const KEYS: &[(&str, DiagCode)] = &[
    (
        "qudt.org/schema/qudt#hasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "//qudt.org/schema/qudt/hasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        r"http:\\qudt.org\schema\qudt\hasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    ("S231:unit:", DiagCode::MalformedDocument),
    ("S231:unit.", DiagCode::MalformedDocument),
    ("S231:.unit", DiagCode::MalformedDocument),
    ("S231:_unit", DiagCode::MalformedDocument),
    ("S231:unit;", DiagCode::MalformedDocument),
    ("<S231:unit>", DiagCode::MalformedDocument),
    ("@unit", DiagCode::MalformedDocument),
    ("@un it", DiagCode::MalformedDocument),
    ("@has Input", DiagCode::MalformedDocument),
    ("@S231:unit", DiagCode::MalformedDocument),
    ("@S231:unit.", DiagCode::MalformedDocument),
    ("@S231: unit", DiagCode::MalformedDocument),
    ("@hasInput", DiagCode::MalformedDocument),
    ("_:unit", DiagCode::MalformedDocument),
    ("s231::unit", DiagCode::MalformedDocument),
    ("Qudt::hasUnit", DiagCode::MalformedDocument),
    ("QUDT::hasUnit", DiagCode::MalformedDocument),
    (
        "http:/data.ashrae.org/S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http:///data.ashrae.org/S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "//data.ashrae.org/S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "data.ashrae.org/S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        r"http:\\data.ashrae.org\S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    ("qudt:HasUnit", DiagCode::MalformedDocument),
    ("S231:hasunit", DiagCode::MalformedDocument),
    ("S231:Unit", DiagCode::MalformedDocument),
    ("S231:unit\u{200B}", DiagCode::MalformedDocument),
    ("qudt:has\u{AD}Unit", DiagCode::MalformedDocument),
    ("qudt:hasUnit\u{200B}", DiagCode::MalformedDocument),
    (
        "HTTP://data.ashrae.org/S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "HTTP://data.ashrae.org/S231#hasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://data.ashrae.org:80/S231#hasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://data.ashrae.org:80/S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    ("QUDT:hasUnit", DiagCode::MalformedDocument),
    ("Qudt:hasUnit", DiagCode::MalformedDocument),
    ("s231:unit", DiagCode::MalformedDocument),
    ("S231:MIN", DiagCode::MalformedDocument),
    ("S231:Max", DiagCode::MalformedDocument),
    ("ex:note\u{200B}", DiagCode::MalformedDocument),
    ("S231:max\u{7}", DiagCode::MalformedDocument),
    (
        "http://DATA.ASHRAE.ORG/S231#min",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://data.ashrae.org/S231/max",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://data.ashrae.org/S231displayUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    // The rows the review of GitHub #822 found loading: letter case in the namespace's path,
    // a near-miss namespace with the name in another case, and a modeled name with no prefix.
    (
        "http://data.ashrae.org/s231#unit",
        DiagCode::MalformedDocument,
    ),
    (
        "http://qudt.org/schema/QUDT#hasUnit",
        DiagCode::MalformedDocument,
    ),
    (
        "HTTP://data.ashrae.org/S231#Unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://DATA.ashrae.org/S231#Min",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    ("Unit", DiagCode::MalformedDocument),
    ("min", DiagCode::MalformedDocument),
    // A namespace's path in another letter case together with another edit, and `hasUnit` in
    // another case in the QUDT unit vocabulary (issue #830).
    (
        "https://data.ashrae.org/s231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://data.ashrae.org:80/s231#min",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "https://qudt.org/schema/QUDT#hasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://qudt.org/vocab/unit/HasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "http://qudt.org/vocab/unit#hasunit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    // An empty path segment in the namespace, an empty prefix, whitespace inside the key (issue
    // #830, owner ruling of 2026-12-01).
    (
        "http://data.ashrae.org//S231#unit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (
        "https://qudt.org//schema/qudt#hasUnit",
        DiagCode::VocabularyNamespaceMismatch,
    ),
    (":unit", DiagCode::MalformedDocument),
    (":note", DiagCode::MalformedDocument),
    ("::unit", DiagCode::MalformedDocument),
    ("S231::unit", DiagCode::MalformedDocument),
    ("qudt::hasUnit", DiagCode::MalformedDocument),
    ("S231: unit", DiagCode::MalformedDocument),
    ("S231 :min", DiagCode::MalformedDocument),
];

#[test]
fn the_golden_loads_and_imports_before_a_key_is_added() {
    // The control: both readers take the document, so each refusal below is the key's.
    let bytes = serde_json::to_vec(&document()).expect("serialize");
    let _ = import_cxf(&bytes, &ImportOptions::new()).expect("the golden imports");
    let _ = Engine::new().load_cxf(&bytes).expect("the golden loads");
}

#[test]
fn a_key_one_edit_from_a_modeled_property_is_refused_by_both_readers_on_every_node() {
    for &(key, code) in KEYS {
        for node in NODES {
            for value in [json!("K"), json!(1.0)] {
                let doc = with(document(), node, key, value);
                assert_eq!(
                    importer_refusal(&doc),
                    unknown_key(node, key),
                    "{key:?} {node}"
                );
                assert_eq!(
                    engine_refusal(&doc),
                    [(code, Some(node.to_owned()))],
                    "{key:?} {node}"
                );
            }
        }
    }
}

#[test]
fn non_ascii_local_names_are_escaped_even_past_the_excerpt() {
    for (key, escape) in [
        ("S231:ｕnit", "\\u{FF55}"),
        ("S231:isСonditionalComponent", "\\u{0421}"),
        ("S231:conditionalExpressiοn", "\\u{03BF}"),
        ("http://data.ashrae.org/S231#u\u{301}nit", "\\u{0301}"),
        ("qudt:hasＵnit", "\\u{FF35}"),
        ("qudt:hasQuantityKindπ", "\\u{03C0}"),
        ("s231:ｕnit", "\\u{FF55}"),
        ("QUDT:hasＵnit", "\\u{FF35}"),
        ("@S231:ｕnit", "\\u{FF55}"),
        ("<S231:ｕnit>", "\\u{FF55}"),
        ("_:Qudt:hasＵnit", "\\u{FF35}"),
        ("<http://qudt.org/schema/qudt/otherπ>", "\\u{03C0}"),
        (&format!("@s231:{}π", "x".repeat(8192)), "\\u{03C0}"),
        ("S231:u\u{E000}nit", "\\u{E000}"),
        ("S231:u\u{2028}nit", "\\u{2028}"),
        ("S231:u\u{2029}nit", "\\u{2029}"),
        ("S231:u\u{3000}nit", "\\u{3000}"),
        ("S231:u\u{1680}nit", "\\u{1680}"),
        ("S231:u\u{A0}nit", "\\u{00A0}"),
        ("http://qudt.org/schema/qudt#hasＵnit", "\\u{FF35}"),
        (&format!("S231:{}π", "a".repeat(8192)), "\\u{03C0}"),
    ] {
        let mut doc = document();
        doc["@context"]["qudt"] = json!("http://qudt.org/schema/qudt#");
        let doc = with(doc, BOUNDARY, key, json!("K"));
        let ImportError { subject, kind, .. } = importer_refusal(&doc);
        assert_eq!(subject, BOUNDARY);
        let ImportErrorKind::UnknownKey { key: shown, .. } = kind else {
            panic!("expected unknown key");
        };
        assert!(shown.contains(escape) && shown.len() < 600, "{shown}");
        assert!(shown.replace('…', "").is_ascii());
        assert_eq!(
            engine_refusal(&doc),
            [(DiagCode::MalformedDocument, Some(subject))]
        );
    }
}

#[test]
fn a_key_that_only_resembles_a_modeled_one_loads_in_the_engine_to_the_same_content_id() {
    // What the engine leaves as a pass-through key changes nothing it reads: the document has
    // the content id it has without the key. The importer, whose key set is closed, refuses
    // every one of them.
    let identity = |doc: &Json| {
        let mut engine = Engine::new();
        let _ = engine
            .load_cxf(&serde_json::to_vec(doc).expect("serialize"))
            .unwrap_or_else(|error| panic!("the engine loads it: {error}"));
        crate::support::cxf::identity(&engine)
    };
    let without = identity(&document());
    for key in [
        "S231:units",
        "S231:Description",
        "https://data.ashrae.org/s231#units",
        "http://data.ashrae.org/./S231#unit",
        "http://www.data.ashrae.org/S231#unit",
        "http://data.ashrae.org:8080/S231#unit",
        "HTTP://data.ashrae.org/S231#description",
        "http://example.org/S231#Unit",
        "http://example.org/v#Unit",
        "s232:unit",
        "Ｓ231:ｕnit",
        "ＱUDT:hasＵnit",
        "ex:ｕnit",
        "Units",
    ] {
        let doc = with(document(), BOUNDARY, key, json!("K"));
        assert_eq!(importer_refusal(&doc), unknown_key(BOUNDARY, key), "{key}");
        assert_eq!(identity(&doc), without, "{key}");
    }
}
