//! The hand-written readers against the derived impls they replace (issue #847): for every input
//! both take the same variant and build the same value, or both refuse, but for an input whose
//! object writes a key twice that no field models, which the derive read as the last value and
//! the reader refuses (issues #898 and #899). The derived types are kept below as the oracle,
//! field for field and attribute for attribute as they stood.

use std::fmt::Debug;

use serde::de::DeserializeOwned;

use crate::dto::{Context, CxfDocument, CxfValue, IriRef, Node, OneOrMany, TermAttr};
use crate::json_text::tests::writes_a_key_twice;

/// The DTO's types with the derived `Deserialize` they had before issue #847.
#[expect(
    dead_code,
    reason = "the oracle's fields are compared through `Debug`, which dead-code analysis ignores"
)]
mod derived {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer};
    use serde_json::Value;

    #[derive(Deserialize, Debug)]
    pub(super) struct CxfDocument {
        #[serde(rename = "@context")]
        pub context: Context,
        #[serde(rename = "@graph")]
        pub graph: Vec<Node>,
        #[serde(flatten)]
        pub other: BTreeMap<String, Value>,
    }

    #[derive(Deserialize, Debug)]
    #[serde(untagged)]
    pub(super) enum Context {
        Map(BTreeMap<String, Value>),
        List(Vec<Value>),
        Iri(String),
    }

    #[derive(Deserialize, Debug)]
    pub(super) struct Node {
        #[serde(rename = "@id", default)]
        pub id: String,
        #[serde(rename = "@type", default)]
        pub r#type: Option<OneOrMany<String>>,
        #[serde(rename = "S231:hasInput", default)]
        pub has_input: OneOrMany<IriRef>,
        #[serde(rename = "S231:hasOutput", default)]
        pub has_output: OneOrMany<IriRef>,
        #[serde(rename = "S231:hasParameter", default)]
        pub has_parameter: OneOrMany<IriRef>,
        #[serde(rename = "S231:hasConstant", default)]
        pub has_constant: OneOrMany<IriRef>,
        #[serde(rename = "S231:containsBlock", default)]
        pub contains_block: OneOrMany<IriRef>,
        #[serde(rename = "S231:hasInstance", default)]
        pub has_instance: OneOrMany<IriRef>,
        #[serde(rename = "S231:isConnectedTo", default)]
        pub is_connected_to: OneOrMany<IriRef>,
        #[serde(rename = "S231:isOfDataType", default)]
        pub is_of_data_type: Option<IriRef>,
        #[serde(rename = "S231:label", default)]
        pub label: Option<OneOrMany<String>>,
        #[serde(rename = "S231:accessSpecifier", default)]
        pub access: Option<String>,
        #[serde(rename = "S231:value", default)]
        pub value: Option<Box<CxfValue>>,
        #[serde(rename = "S231:min", default)]
        pub min: Option<Box<CxfValue>>,
        #[serde(rename = "S231:max", default)]
        pub max: Option<Box<CxfValue>>,
        #[serde(rename = "S231:nominal", default)]
        pub nominal: Option<Box<CxfValue>>,
        #[serde(rename = "S231:unit", default)]
        pub unit: Option<Box<TermAttr>>,
        #[serde(rename = "S231:quantity", default)]
        pub quantity: Option<Box<TermAttr>>,
        #[serde(rename = "S231:displayUnit", default)]
        pub display_unit: Option<Box<TermAttr>>,
        #[serde(rename = "S231:isFinal", default)]
        pub is_final: Option<bool>,
        #[serde(rename = "S231:isArray", default)]
        pub is_array: Option<bool>,
        #[serde(rename = "S231:numberDimensions", default)]
        pub n_dims: Option<i64>,
        #[serde(rename = "S231:sizeOfDimensions", default)]
        pub size_dims: Option<String>,
        #[serde(rename = "S231:hasFmuPath", default)]
        pub fmu_path: Option<String>,
        #[serde(rename = "S231:isConditionalComponent", default)]
        pub is_conditional: Option<bool>,
        #[serde(rename = "S231:conditionalExpression", default)]
        pub cond_expr: Option<String>,
        #[serde(rename = "S231:isReplaceable", default)]
        pub is_replaceable: Option<bool>,
        #[serde(flatten)]
        pub other: BTreeMap<String, Value>,
    }

    #[derive(Deserialize, Debug)]
    pub(super) struct IriRef {
        #[serde(rename = "@id")]
        pub id: String,
        #[serde(flatten)]
        pub other: BTreeMap<String, Value>,
    }

    #[derive(Debug, Default)]
    pub(super) enum OneOrMany<T> {
        #[default]
        None,
        One(T),
        Many(Vec<T>),
    }

    impl<'de, T: Deserialize<'de>> Deserialize<'de> for OneOrMany<T> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            #[derive(Deserialize)]
            #[serde(untagged)]
            enum Helper<T> {
                Many(Vec<T>),
                One(T),
            }
            Ok(match Helper::deserialize(deserializer)? {
                Helper::Many(v) => OneOrMany::Many(v),
                Helper::One(t) => OneOrMany::One(t),
            })
        }
    }

    #[derive(Deserialize, Debug)]
    #[serde(untagged)]
    pub(super) enum CxfValue {
        Bool(bool),
        Int(i64),
        Float(f64),
        Typed {
            #[serde(rename = "@value")]
            value: String,
            #[serde(rename = "@type")]
            datatype: String,
            #[serde(flatten)]
            extra: BTreeMap<String, Value>,
        },
        List(Vec<CxfValue>),
        Expr(String),
    }

    #[derive(Deserialize, Debug)]
    #[serde(untagged)]
    pub(super) enum TermAttr {
        Bare(String),
        Typed {
            #[serde(rename = "@value")]
            value: String,
            #[serde(rename = "@type")]
            datatype: String,
            #[serde(flatten)]
            extra: BTreeMap<String, Value>,
        },
        Iri {
            #[serde(rename = "@id")]
            id: String,
            #[serde(flatten)]
            extra: BTreeMap<String, Value>,
        },
        Other(Value),
    }
}

/// Read `text` as `New` and as `Old`, from the bytes and from a parsed `serde_json::Value` (the
/// path `property_keys` re-reads a node by), and assert both read it alike: the same value, by
/// `Debug`, or both a refusal (whose messages can differ: the module header says where); or, for
/// a text that writes a key twice, the reader's refusal of the repeat where the derive kept the
/// last value. A parsed value holds each key once, so from it the two always agree. Returns the
/// new reader's result from the bytes.
fn agree<New, Old>(text: &str) -> Result<New, serde_json::Error>
where
    New: DeserializeOwned + Debug,
    Old: DeserializeOwned + Debug,
{
    let new = serde_json::from_str::<New>(text);
    let old = serde_json::from_str::<Old>(text);
    match (&new, &old) {
        (Ok(new), Ok(old)) => assert_eq!(format!("{new:?}"), format!("{old:?}"), "{text}"),
        (Err(_), Err(_)) => {}
        (Err(error), Ok(_)) if writes_a_key_twice(text.as_bytes()) => assert!(
            error.to_string().starts_with("an object writes the key `"),
            "{text}: {error}"
        ),
        _ => panic!("{text}: the reader gave {new:?}, the derive {old:?}"),
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
        let new = serde_json::from_value::<New>(value.clone());
        let old = serde_json::from_value::<Old>(value);
        match (&new, &old) {
            (Ok(new), Ok(old)) => assert_eq!(format!("{new:?}"), format!("{old:?}"), "{text}"),
            (Err(_), Err(_)) => {}
            _ => panic!("{text} as a value: the reader gave {new:?}, the derive {old:?}"),
        }
    }
    new
}

/// Values every reader is tried with: scalars at each number boundary, strings with escapes,
/// lists, nested lists and objects of each typed-literal and IRI-node shape, repeated keys
/// included.
const VALUES: &[&str] = &[
    "true",
    "false",
    "null",
    "0",
    "-1",
    "-0",
    "-0.0",
    "1.5",
    "1e300",
    "-9223372036854775808",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551615",
    "18446744073709551616",
    r#""""#,
    r#""x""#,
    r#""a\"bA""#,
    "[]",
    "[0]",
    r#"[0,1.5,"x",true]"#,
    "[[]]",
    "[[0],[1,[2]]]",
    "[null]",
    "[0,null]",
    r#"[{"@value":"1","@type":"t"}]"#,
    "[{}]",
    "{}",
    r#"{"@value":"1","@type":"t"}"#,
    r#"{"@value":"1","@type":"t","x":[1,{"y":2}]}"#,
    r#"{"@value":"1"}"#,
    r#"{"@type":"t"}"#,
    r#"{"@value":1,"@type":"t"}"#,
    r#"{"@value":"1","@type":2}"#,
    r#"{"@value":null,"@type":"t"}"#,
    r#"{"@value":["a"],"@type":"t"}"#,
    r#"{"@value":"1","@value":"2","@type":"t"}"#,
    r#"{"@value":"1","@type":"t","@type":"u"}"#,
    r#"{"@value":"1","@type":"t","x":1,"x":2}"#,
    r#"{"@value":"1","@type":"t","@context":{"a":"b"}}"#,
    r#"{"@type":"t","@value":"1","@id":5}"#,
    r#"{"@id":"x"}"#,
    r#"{"@id":"x","y":1}"#,
    r#"{"@id":"x","@id":"y"}"#,
    r#"{"@id":5}"#,
    r#"{"@id":null}"#,
    r#"{"@value":"K","@type":"t","@id":"u"}"#,
    r#"{"@value":"K","@value":"L","@type":"t","@id":"u"}"#,
    r#"{"@value":1,"@type":"t","@id":"u"}"#,
    r#"{"@id":"u","@value":"K"}"#,
    r#"{"x":1,"x":2}"#,
    r#"["a","b"]"#,
    r#"["a",5]"#,
    r#"[["a"]]"#,
    r#"[{"@id":"x"},{"@id":"y","z":[]}]"#,
    r#"[{"x":1}]"#,
    r#"[{"@id":5}]"#,
    r#"{"S231":"http://data.ashrae.org/S231#","a":{"@id":"b"}}"#,
    r#"["http://x",{"b":"c"}]"#,
];

/// The backslash, built from its code point so that no editor or tool can turn the escapes below
/// into the characters they stand for (as `document_budget_tests.rs` does).
const BACKSLASH: char = '\u{5c}';

/// Values that spell a string or a key with JSON escapes: a `\u` escape of an ASCII letter, of
/// `@`, an escaped quote, and every character of a modeled key escaped.
fn escaped_values() -> Vec<String> {
    let u = |c: char| format!("{BACKSLASH}u{:04x}", u32::from(c));
    let every = |key: &str| key.chars().map(u).collect::<String>();
    let values = vec![
        format!(r#""a{BACKSLASH}"b{}""#, u('A')),
        format!(r#"{{"{}value":"1","{}type":"t"}}"#, u('@'), u('@')),
        format!(r#"{{"{}":"1","@type":"t","x":1}}"#, every("@value")),
        format!(r#"{{"{}":"u","y":"{}"}}"#, every("@id"), u('z')),
        format!(r#"[{{"{}id":"x"}}]"#, u('@')),
        format!(r#"{{"{}":"urn:a","{}":"z"}}"#, every("S231"), every("x")),
    ];
    for value in &values {
        assert!(value.contains(BACKSLASH), "{value} holds no escape");
    }
    values
}

#[test]
fn every_value_reads_as_the_derive_read_it() {
    let escaped = escaped_values();
    let all = VALUES
        .iter()
        .copied()
        .chain(escaped.iter().map(String::as_str));
    for text in all {
        agree::<CxfValue, derived::CxfValue>(text).ok();
        agree::<TermAttr, derived::TermAttr>(text).ok();
        agree::<OneOrMany<String>, derived::OneOrMany<String>>(text).ok();
        agree::<OneOrMany<IriRef>, derived::OneOrMany<derived::IriRef>>(text).ok();
        agree::<IriRef, derived::IriRef>(text).ok();
        agree::<Context, derived::Context>(text).ok();
        agree::<Option<Box<CxfValue>>, Option<Box<derived::CxfValue>>>(text).ok();
    }
    // An escaped key is the key it spells: `@value` and `@type` make a typed literal.
    let Ok(CxfValue::Typed(typed)) = serde_json::from_str::<CxfValue>(&escaped[1]) else {
        panic!("an escaped typed literal");
    };
    assert_eq!(typed.value, "1");
}

#[test]
fn a_value_of_no_arm_is_refused_with_the_derives_message() {
    // The derive's text, word for word, from the bytes and from a parsed value.
    for text in ["null", "[null]", "[0,[{}]]", "{}", r#"{"@value":"1"}"#] {
        let Err(error) = serde_json::from_str::<CxfValue>(text) else {
            panic!("{text} matches no arm");
        };
        assert!(
            error
                .to_string()
                .starts_with("data did not match any variant of untagged enum CxfValue"),
            "{text}: {error}"
        );
    }
    for text in ["5", "true", "null"] {
        let Err(error) = serde_json::from_str::<Context>(text) else {
            panic!("{text} is no context");
        };
        assert!(
            error
                .to_string()
                .starts_with("data did not match any variant of untagged enum Context"),
            "{text}: {error}"
        );
    }
}

/// A node's value under `key`, with `rest` written after it.
fn node(key: &str, value: &str, rest: &str) -> String {
    format!(r#"{{"@id":"urn:n","{key}":{value}{rest}}}"#)
}

#[test]
fn every_node_key_reads_as_the_derive_read_it() {
    let keys = [
        "@id",
        "@type",
        "S231:hasInput",
        "S231:isConnectedTo",
        "S231:isOfDataType",
        "S231:label",
        "S231:accessSpecifier",
        "S231:value",
        "S231:min",
        "S231:nominal",
        "S231:unit",
        "S231:displayUnit",
        "S231:isFinal",
        "S231:numberDimensions",
        "S231:sizeOfDimensions",
        "S231:hasFmuPath",
        "cdlLineNumStart",
        "@context",
        "http://data.ashrae.org/S231#value",
    ];
    for key in keys {
        for value in VALUES {
            agree::<Node, derived::Node>(&node(key, value, "")).ok();
            // Written twice: a modeled key is a duplicate field, as the derive's was; any other
            // key, which the derive kept the last value of, is refused as a repeat.
            agree::<Node, derived::Node>(&node(key, value, &format!(r#","{key}":"z""#))).ok();
        }
    }
    for text in ["{}", "[]", r#""x""#, "5", "null"] {
        agree::<Node, derived::Node>(text).ok();
    }
    // A modeled key with every character escaped is that key.
    let every = |key: &str| {
        key.chars()
            .map(|c| format!("{BACKSLASH}u{:04x}", u32::from(c)))
            .collect::<String>()
    };
    for (key, value) in [
        ("S231:value", "[1,2]"),
        ("@type", r#"["a"]"#),
        ("S231:hasInput", r#"{"@id":"a"}"#),
    ] {
        let text = node(&every(key), value, "");
        assert!(text.contains(BACKSLASH));
        agree::<Node, derived::Node>(&text).ok();
        agree::<Node, derived::Node>(&node(&every(key), value, &format!(r#","{key}":1"#))).ok();
    }
}

#[test]
fn the_document_reads_as_the_derive_read_it() {
    let graph = r#""@graph":[{"@id":"urn:a"},{"@id":"urn:b","x":[1]}]"#;
    let context = r#""@context":{"S231":"http://data.ashrae.org/S231#"}"#;
    for text in [
        format!("{{{context},{graph}}}"),
        format!(r#"{{{context},{graph},"x":{{"y":[1,2]}},"x":3}}"#),
        format!("{{{graph}}}"),
        format!("{{{context}}}"),
        "{}".to_owned(),
        format!("{{{context},{graph},{graph}}}"),
        format!("{{{context},{context},{graph}}}"),
        format!(r#"{{"@context":5,{graph}}}"#),
        r#"{"@context":[],"@graph":{}}"#.to_owned(),
        "[]".to_owned(),
    ] {
        agree::<CxfDocument, derived::CxfDocument>(&text).ok();
    }
    // The refusal a host is shown for a document with no `@context` is the derive's, position
    // included (`oce-cli`'s transcripts pin it).
    let missing = r#"{"@graph":[]}"#;
    let new = serde_json::from_str::<CxfDocument>(missing).unwrap_err();
    let old = serde_json::from_str::<derived::CxfDocument>(missing).unwrap_err();
    assert_eq!(new.to_string(), old.to_string());
    assert!(
        new.to_string().starts_with("missing field `@context`"),
        "{new}"
    );
}

/// Every CXF document git tracks under `crates/` and `third_party/` (the census
/// `parameter_grounding_corpus` pins), found by walking the two trees.
fn corpus() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    let mut stack = vec![root.join("crates"), root.join("third_party")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a corpus directory reads") {
            let path = entry.expect("an entry reads").path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if name != "target" && !name.starts_with('.') {
                    stack.push(path);
                }
            } else if name.ends_with(".jsonld") || name.ends_with(".cxf.json") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn every_corpus_document_reads_as_the_derive_read_it() {
    let documents = corpus();
    assert!(documents.len() >= 265, "{} documents", documents.len());
    for path in documents {
        let bytes = std::fs::read(&path).expect("the document reads");
        let new = serde_json::from_slice::<CxfDocument>(&bytes);
        let old = serde_json::from_slice::<derived::CxfDocument>(&bytes);
        match (&new, &old) {
            (Ok(new), Ok(old)) => {
                assert_eq!(format!("{new:?}"), format!("{old:?}"), "{}", path.display())
            }
            (Err(new), Err(old)) => assert_eq!(new.to_string(), old.to_string()),
            _ => panic!("{}: {new:?} against {old:?}", path.display()),
        }
    }
}

#[test]
fn a_list_holds_no_spare_room() {
    // Five elements grow a list to room for eight; the reader gives the room back.
    let Ok(CxfValue::List(list)) = serde_json::from_str::<CxfValue>("[0,1,2,3,[4,5,6,7,8]]") else {
        panic!("a list");
    };
    assert_eq!(list.capacity(), list.len());
    let Some(CxfValue::List(inner)) = list.last() else {
        panic!("a nested list");
    };
    assert_eq!(inner.capacity(), inner.len());
    let Ok(OneOrMany::Many(types)) = serde_json::from_str::<OneOrMany<String>>(r#"["a","b","c"]"#)
    else {
        panic!("a list of strings");
    };
    assert_eq!(types.capacity(), types.len());
    let Ok(Context::List(context)) = serde_json::from_str::<Context>(r#"["a","b","c"]"#) else {
        panic!("a context list");
    };
    assert_eq!(context.capacity(), context.len());
}
