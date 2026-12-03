//! The modeled-term lists of [`super`], pinned against the DTO and against near spellings.

use serde_json::{Map, Value as Json};

use super::*;
use crate::TermAttr;
use crate::json_text::JsonText;

/// What the authored bytes say of the one node `written`, every key's value written down: what
/// [`normalize`] hands [`rewrite`] for a node it reads from a document.
pub(super) fn authored(written: &str) -> AuthoredGraph {
    AuthoredGraph::read(format!(r#"{{"@graph":[{written}]}}"#).as_bytes(), &|_| true)
        .expect("the node reads")
}

/// Build a node carrying every modeled term under its compact key.
fn every_compact_term() -> Json {
    let mut object = Map::new();
    object.insert("@id".into(), Json::from("http://example.org#n"));
    for term in MODELED_TERMS {
        let value = match term {
            "isFinal" | "isArray" | "isConditionalComponent" | "isReplaceable" => Json::Bool(true),
            "numberDimensions" => Json::from(1),
            "hasInput" | "hasOutput" | "hasParameter" | "hasConstant" | "containsBlock"
            | "hasInstance" | "isConnectedTo" | "isOfDataType" | "displayUnit" => {
                serde_json::json!({ "@id": "http://example.org#x" })
            }
            _ => Json::from("x"),
        };
        object.insert(format!("S231:{term}"), value);
    }
    Json::Object(object)
}

#[test]
fn modeled_terms_are_exactly_the_typed_node_fields() {
    let json = every_compact_term();
    let node: Node = serde_json::from_value(json.clone()).expect("every term deserializes");
    assert!(
        node.other.is_empty(),
        "a listed term fell into pass-through: {:?}",
        node.other.keys().collect::<Vec<_>>()
    );
    // The reverse direction: every key the DTO can emit besides `@id`/`@type` is listed.
    let emitted = serde_json::to_value(&node).expect("serialize");
    let emitted: Vec<&str> = emitted
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .filter(|key| !key.starts_with('@'))
        .collect();
    assert_eq!(emitted.len(), MODELED_TERMS.len());
    for key in emitted {
        let term = key.strip_prefix("S231:").expect("compact S231 key");
        assert!(MODELED_TERMS.contains(&term), "unlisted modeled key {key}");
    }
}

#[test]
fn modeled_term_matches_only_whole_terms_after_the_namespace() {
    let ns = S231_CONTEXT_IRI;
    let modeled_term = |iri: &str| modeled_term(Iri::whole(iri), ns);
    assert_eq!(modeled_term(&format!("{ns}min")), Some("min"));
    assert_eq!(modeled_term(&format!("{ns}minimum")), None);
    assert_eq!(modeled_term(&format!("{ns}Min")), None);
    assert_eq!(modeled_term(ns), None);
    assert_eq!(modeled_term("http://example.org#min"), None);
    assert_eq!(modeled_term(&format!("{ns}moSource")), None);
}

#[test]
fn the_second_s231_spellings_name_their_modeled_terms_and_nothing_near_them_does() {
    let ns = S231_CONTEXT_IRI;
    let modeled_term = |iri: &str| modeled_term(Iri::whole(iri), ns);
    assert_eq!(modeled_term(&format!("{ns}hasUnit")), Some("unit"));
    assert_eq!(
        modeled_term(&format!("{ns}hasDisplayUnit")),
        Some("displayUnit")
    );
    for near in [
        "hasunit",
        "HasUnit",
        "hasUnits",
        "hasUnit ",
        "hasDisplayunit",
        "hasQuantity",
        "hasQuantityKind",
    ] {
        assert_eq!(modeled_term(&format!("{ns}{near}")), None, "{near}");
    }
    // Every second spelling reads as a term the DTO models.
    for (_, modeled) in S231_SPELLINGS {
        assert!(MODELED_TERMS.contains(&modeled), "{modeled}");
    }
}

#[test]
fn has_unit_is_the_one_qudt_schema_term_read_in_both_schema_namespaces() {
    let qudt_term = |iri: &str| qudt_term(Iri::whole(iri));
    for ns in QUDT_SCHEMA_NAMESPACES {
        assert_eq!(qudt_term(&format!("{ns}hasUnit")), Some("unit"), "{ns}");
        for other in [
            "hasQuantityKind",
            "hasDisplayUnit",
            "unit",
            "hasunit",
            "hasUnit ",
            "hasUnits",
            "",
        ] {
            assert_eq!(qudt_term(&format!("{ns}{other}")), None, "{ns}{other}");
        }
    }
    for iri in [
        "qudt:hasUnit",
        "hasUnit",
        "https://qudt.org/schema/qudt#hasUnit",
        "http://qudt.org/schema/qudthasUnit",
        "http://qudt.org/vocab/unit#hasUnit",
        "http://example.org/qudt#hasUnit",
    ] {
        assert_eq!(qudt_term(iri), None, "{iri}");
    }
}

/// The S231 namespace's spelling of `term` as a full IRI.
fn by_iri(term: &str) -> String {
    format!("http://data.ashrae.org/S231#{term}")
}

/// One key the rewrite renames: the key as written, the modeled term it names, its JSON value.
type Spelled = (&'static str, &'static str, &'static str);

/// What a node writes beside its aliases: modeled fields of every shape (an edge written as
/// `[]`, references and a typed literal with keys of their own, a list value) and keys no field
/// models whose text is not what was written (members out of order, a repeated key, numbers
/// `serde_json` respells, keys that sort before and after every alias).
const BESIDE: &str = concat!(
    r#""@id":"urn:n","@type":["t","u"],"S231:quantity":"q","S231:hasOutput":[],"#,
    r#""S231:hasParameter":[{"@id":"p","k":{"z":1,"a":[2.0]}},{"@id":"q"}],"#,
    r#""S231:max":{"@value":"1","@type":"d","e":[1.0,{"b":1,"a":2}]},"S231:isArray":true,"#,
    r#""S231:nominal":[1,[2.50,"x"],1e3],"S231:isOfDataType":{"@id":"S231:Real"},"#,
    r#""zz":[1.0,1e5,-0.0,{"b":1,"a":{"":[]},"b":2}],"A":"x","#,
    r#""http://example.org#k":{"@id":"x"},"m":18446744073709551616"#,
);

/// A node that writes [`BESIDE`], `more`, and each of `spelled`, with the aliases the rewrite
/// is handed for them, in the order of the node's keys as [`KeyScope::aliases_of`] gives them,
/// and what its authored bytes say of it.
fn node_with_aliases(more: &str, spelled: &[Spelled]) -> (Node, Vec<Alias>, AuthoredGraph) {
    let mut written = format!("{{{BESIDE}{more}");
    for (key, _, value) in spelled {
        written.push_str(&format!(r#","{key}":{value}"#));
    }
    written.push('}');
    let node: Node = serde_json::from_str(&written).expect("the node reads");
    let graph = authored(&written);
    let aliases = node
        .other
        .keys()
        .filter_map(|held| {
            let (key, term, _) = spelled.iter().find(|(key, ..)| *key == held)?;
            Some(Alias {
                key: (*key).to_owned(),
                term,
            })
        })
        .collect();
    (node, aliases, graph)
}

/// Move `key`'s value to the compact `S231:<term>` key.
fn rename(object: &mut Map<String, Json>, key: &str, term: &str) {
    if let Some(value) = object.remove(key) {
        object.insert(format!("S231:{term}"), value);
    }
}

/// The rewrite as it was before issue #875: the whole node written to a `serde_json::Value`,
/// each alias renamed, and the node read back from it.
fn reread_whole(node: &Node, aliases: &[Alias]) -> Result<Node, serde_json::Error> {
    let Ok(Json::Object(mut object)) = serde_json::to_value(node) else {
        panic!("a node writes as an object");
    };
    for alias in aliases {
        rename(&mut object, &alias.key, alias.term);
    }
    serde_json::from_value(Json::Object(object))
}

fn written(node: &Node) -> String {
    serde_json::to_string(node).expect("the node writes")
}

const LABEL: &str = "http://data.ashrae.org/S231#label";
const UNIT: &str = "http://data.ashrae.org/S231#unit";

#[test]
fn a_rewrite_reads_the_aliases_alone_and_gives_the_node_a_whole_reread_gave() {
    let every_term: Vec<(String, &str)> = MODELED_TERMS
        .iter()
        .filter(|term| !BESIDE.contains(&format!("S231:{term}\"")))
        .map(|term| (by_iri(term), *term))
        .collect();
    let every_term: Vec<Spelled> = every_term
        .iter()
        .map(|(key, term)| {
            let value = match *term {
                "isFinal" | "isConditionalComponent" | "isReplaceable" => "true",
                "numberDimensions" => "2",
                "hasInput" | "hasConstant" | "containsBlock" | "hasInstance" | "isConnectedTo" => {
                    r#"[{"@id":"a"},{"@id":"b","k":[{}]}]"#
                }
                "displayUnit" | "unit" => r#"{"@id":"u","extra":{"z":1,"a":2}}"#,
                "value" | "min" => "1.50",
                _ => r#""x""#,
            };
            (&*key.clone().leak(), *term, value)
        })
        .collect();
    let cases: [(&str, Vec<Spelled>); 11] = [
        ("", vec![(LABEL, "label", r#""l""#)]),
        ("", every_term),
        // The second spellings: they sort before every lowercase key, and after `A`.
        (
            "",
            vec![("S231:hasUnit", "unit", r#"{"@id":"u","z":{"b":1,"a":2}}"#)],
        ),
        ("", vec![("qudt:hasUnit", "unit", r#""degC""#)]),
        (
            "",
            vec![(
                "S231:hasDisplayUnit",
                "displayUnit",
                r#"{"@value":"1","@type":"d","e":0}"#,
            )],
        ),
        // Values of every shape a field reads, an empty list and a list in a list among them.
        (
            "",
            vec![
                (LABEL, "label", r#"["a","b"]"#),
                ("urn:v", "value", "[1,[2.0,\"x\"],[]]"),
            ],
        ),
        (
            "",
            vec![
                ("urn:i", "hasInput", "[]"),
                ("urn:c", "hasConstant", r#"{"@id":"c"}"#),
            ],
        ),
        // `null` reads as an absent key where the field is optional.
        (
            "",
            vec![(LABEL, "label", "null"), ("urn:v", "value", "null")],
        ),
        (
            "",
            vec![("urn:f", "isFinal", "null"), (UNIT, "unit", "null")],
        ),
        // A node that holds a `@context` of its own, which is refused later, not here.
        (
            r#","@context":{"p":"urn:p#","q":{"@id":"x"}}"#,
            vec![(UNIT, "unit", r#""K""#)],
        ),
        // Modeled fields far larger than the alias: none is written or read again.
        (
            r#","S231:value":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]"#,
            vec![(LABEL, "label", r#""l""#)],
        ),
    ];
    for (more, spelled) in cases {
        let (mut node, aliases, graph) = node_with_aliases(more, &spelled);
        assert_eq!(aliases.len(), spelled.len(), "{spelled:?}");
        let kept = node.other.len() - aliases.len();
        let whole = reread_whole(&node, &aliases).expect("re-reads");
        let mut diags = DiagnosticList::new();
        let as_written = |key: &str| graph.value(0, key);
        rewrite(
            &mut node,
            &aliases,
            "urn:n",
            &mut |_| false,
            &as_written,
            &mut diags,
        );
        assert_eq!(diags.raised(), 0, "{spelled:?}");
        assert_eq!(written(&node), written(&whole), "{spelled:?}");
        assert_eq!(format!("{node:?}"), format!("{whole:?}"), "{spelled:?}");
        for alias in &aliases {
            assert!(!node.other.contains_key(&alias.key), "{} moved", alias.key);
        }
        assert_eq!(
            node.other.len(),
            kept,
            "the other keys stay: {:?}",
            node.other
        );
    }
}

/// A refused rewrite: what the node writes beside [`BESIDE`], its aliased keys, a compact key
/// the authored node held that the DTO dropped, and the refusals in order (none listed: the one
/// the whole re-read's error gives).
type Refused = (
    &'static str,
    Vec<Spelled>,
    Option<&'static str>,
    Vec<String>,
);

#[test]
fn a_refused_rewrite_leaves_the_node_as_it_was_read() {
    // Each refused as the whole re-read refused it, once a cause, with the node untouched: a
    // value that does not fit its field (alone, and after one that fits); a term the node
    // already holds a modeled value for; a compact key the authored node held that the DTO
    // dropped; and two aliases of one term, which name the first of them.
    let fits = |keys: &str, error: &str| {
        format!(
            "node `urn:n` carries a modeled property written as `{keys}` whose value does not \
             fit the modeled field: {error}"
        )
    };
    let twice = |term: &str, first: &str, second: &str| {
        format!(
            "node `urn:n` writes `S231:{term}` twice, as `{first}` and as `{second}`; a property \
             must have exactly one spelling"
        )
    };
    let cases: [Refused; 9] = [
        (
            "",
            vec![("urn:d", "numberDimensions", r#""x""#)],
            None,
            vec![fits("urn:d", "invalid type: string \"x\", expected i64")],
        ),
        (
            "",
            vec![(LABEL, "label", r#""l""#), ("urn:f", "isFinal", "[1]")],
            None,
            vec![fits(
                &format!("{LABEL}`, `urn:f"),
                "invalid type: sequence, expected a boolean",
            )],
        ),
        (
            "",
            vec![("urn:q", "quantity", r#""q2""#)],
            None,
            vec![twice("quantity", "S231:quantity", "urn:q")],
        ),
        (
            "",
            vec![(LABEL, "label", r#""l""#)],
            Some("S231:label"),
            vec![twice("label", "S231:label", LABEL)],
        ),
        (
            "",
            vec![("S231:hasUnit", "unit", r#""a""#), (UNIT, "unit", r#""b""#)],
            None,
            vec![twice("unit", "S231:hasUnit", UNIT)],
        ),
        (
            "",
            vec![
                ("S231:hasUnit", "unit", r#""a""#),
                (UNIT, "unit", r#""b""#),
                ("qudt:hasUnit", "unit", r#""c""#),
                ("urn:q", "quantity", r#""q2""#),
            ],
            None,
            vec![
                twice("unit", "S231:hasUnit", UNIT),
                twice("unit", "S231:hasUnit", "qudt:hasUnit"),
                twice("quantity", "S231:quantity", "urn:q"),
            ],
        ),
        // An edge the node authored as `[]`, which the DTO holds and a write drops, beside an
        // alias of the same edge: the authored bytes show the compact key.
        (
            r#","S231:hasInput":[]"#,
            vec![("urn:i", "hasInput", r#"{"@id":"a"}"#)],
            Some("S231:hasInput"),
            vec![twice("hasInput", "S231:hasInput", "urn:i")],
        ),
        // `null` where the field reads none: refused in the whole re-read's words.
        ("", vec![("urn:i", "hasInput", "null")], None, vec![]),
        (
            "",
            vec![
                ("urn:d", "numberDimensions", "1.5"),
                ("urn:f", "isFinal", "null"),
            ],
            None,
            vec![],
        ),
    ];
    for (more, spelled, explicit, messages) in cases {
        let (mut node, aliases, graph) = node_with_aliases(more, &spelled);
        let before = (written(&node), format!("{node:?}"));
        let whole = reread_whole(&node, &aliases);
        let mut diags = DiagnosticList::new();
        rewrite(
            &mut node,
            &aliases,
            "urn:n",
            &mut |key| explicit == Some(key),
            &|key| graph.value(0, key),
            &mut diags,
        );
        let (listed, _) = diags.into_parts();
        let raised: Vec<&str> = listed.iter().map(|d| d.message.as_str()).collect();
        let messages = if messages.is_empty() {
            let keys: Vec<&str> = aliases.iter().map(|alias| alias.key.as_str()).collect();
            let error = whole.as_ref().expect_err("the whole re-read refuses it");
            vec![fits(&keys.join("`, `"), &error.to_string())]
        } else {
            messages
        };
        assert_eq!(raised, messages, "{spelled:?}");
        for diagnostic in &listed {
            assert_eq!(diagnostic.code, DiagCode::MalformedDocument);
            assert_eq!(diagnostic.subject.as_deref(), Some("urn:n"));
        }
        if let Err(error) = whole {
            assert!(raised[0].ends_with(&error.to_string()), "{error}");
        }
        assert_eq!((written(&node), format!("{node:?}")), before, "{spelled:?}");
    }
}

#[test]
fn a_term_with_a_repeated_member_stays_unread_where_a_whole_reread_read_it() {
    // The one place the rewrite differs from the whole-node re-read it replaces. A term whose
    // `@value`, `@type` or `@id` is written twice is no typed literal and no IRI node: it is
    // held as `TermAttr::Other`, its text with each member once, and the resolver refuses it.
    // The whole re-read wrote that text and read it back, where it is a typed literal or an
    // IRI node, so the same term loaded on a node that also wrote any key by its IRI. The
    // rewrite leaves the field as it was read, which is what a node without such a key holds.
    for (term, repeated) in [
        ("unit", r#"{"@value":"K","@value":"K","@type":"t"}"#),
        ("displayUnit", r#"{"@value":"Q","@type":"t","@type":"t"}"#),
        ("displayUnit", r#"{"@id":"unit:DEG_C","@id":"unit:DEG_C"}"#),
        ("unit", r#"{"@id":"a","@id":"b","k":1}"#),
    ] {
        let more = format!(r#","S231:{term}":{repeated}"#);
        let (mut node, aliases, graph) = node_with_aliases(&more, &[(LABEL, "label", r#""l""#)]);
        // (`S231:quantity`, the third field of this kind, is what `BESIDE` writes: the
        // crate's `resolve_property_keys` tests hold all three through `import_cxf`.)
        let held = |node: &Node| match term {
            "unit" => node.unit.clone(),
            _ => node.display_unit.clone(),
        };
        assert!(matches!(held(&node).as_deref(), Some(TermAttr::Other(_))));
        let whole = reread_whole(&node, &aliases).expect("re-reads");
        assert!(
            matches!(
                held(&whole).as_deref(),
                Some(TermAttr::Typed { .. } | TermAttr::Iri { .. })
            ),
            "the whole re-read read `{term}` as a term: {:?}",
            held(&whole)
        );
        let mut diags = DiagnosticList::new();
        rewrite(
            &mut node,
            &aliases,
            "urn:n",
            &mut |_| false,
            &|key| graph.value(0, key),
            &mut diags,
        );
        assert_eq!(diags.raised(), 0);
        // What the node reads as with the compact key in place of the alias.
        let compact = format!(r#"{{{BESIDE}{more},"S231:label":"l"}}"#);
        let compact: Node = serde_json::from_str(&compact).expect("reads");
        assert_eq!(
            format!("{:?}", held(&node)),
            format!("{:?}", held(&compact)),
            "{term}"
        );
        assert_eq!(written(&node), written(&compact), "{term}");
        assert_ne!(
            format!("{:?}", held(&node)),
            format!("{:?}", held(&whole)),
            "{term}"
        );
    }
}

/// A node that writes every key of [`dto_read_objects::NODE_KEYS`].
fn every_key() -> Node {
    let Json::Object(mut object) = every_compact_term() else {
        panic!("an object");
    };
    object.insert("@type".into(), Json::from("t"));
    serde_json::from_value(Json::Object(object)).expect("reads")
}

#[test]
fn each_modeled_key_is_held_to_its_own_field() {
    use crate::dto_read_objects::{NODE_KEYS, move_field, writes_field};
    let writes = |node: &Node| {
        let Ok(Json::Object(object)) = serde_json::to_value(node) else {
            panic!("a node writes as an object");
        };
        object
    };
    let full = every_key();
    let empty: Node = serde_json::from_str(r#"{"S231:hasInput":[],"zz":1}"#).expect("reads");
    assert_eq!(NODE_KEYS.len(), MODELED_TERMS.len() + 2);
    for key in NODE_KEYS {
        // Whether the field is written is whether the key is in what the node writes.
        assert!(writes(&full).contains_key(key), "{key}");
        assert!(writes_field(&full, key), "{key}");
        assert_eq!(
            writes_field(&empty, key),
            writes(&empty).contains_key(key),
            "{key}"
        );
        assert_eq!(writes_field(&empty, key), key == "@id", "{key}");
        // Moving the key's field moves that key and no other.
        let (mut from, mut into) = (full.clone(), empty.clone());
        move_field(&mut from, &mut into, key);
        let (mut left, mut moved) = (writes(&full), writes(&empty));
        let value = left.remove(key).expect("written");
        moved.insert(key.to_owned(), value);
        if key == "@id" {
            left.insert(key.to_owned(), Json::from(""));
        }
        assert_eq!(writes(&from), left, "{key}");
        assert_eq!(writes(&into), moved, "{key}");
    }
    for key in [
        "",
        "zz",
        "S231:hasinput",
        "hasInput",
        "S231:hasUnit",
        "@context",
    ] {
        assert!(!writes_field(&full, key), "{key}");
        let (mut from, mut into) = (full.clone(), empty.clone());
        move_field(&mut from, &mut into, key);
        assert_eq!(
            (writes(&from), writes(&into)),
            (writes(&full), writes(&empty))
        );
    }
}

#[test]
fn every_modeled_term_a_node_already_writes_refuses_an_alias_of_it() {
    // A field mistaken for another here would let the alias overwrite the node's own value.
    let full = every_key();
    for term in MODELED_TERMS {
        // The same node with every other term absent too, so only this one can refuse.
        for others in [true, false] {
            let mut node = if others {
                full.clone()
            } else {
                let Json::Object(object) = every_compact_term() else {
                    panic!("an object");
                };
                let key = format!("S231:{term}");
                let only: Map<String, Json> =
                    object.into_iter().filter(|(k, _)| *k == key).collect();
                serde_json::from_value(Json::Object(only)).expect("reads")
            };
            node.other.insert(&by_iri(term), JsonText::string("x"));
            let before = (written(&node), format!("{node:?}"));
            let aliases = [Alias {
                key: by_iri(term),
                term,
            }];
            let mut diags = DiagnosticList::new();
            // The alias's value is never asked for: the second spelling is refused first.
            rewrite(
                &mut node,
                &aliases,
                "urn:n",
                &mut |_| false,
                &|_| None,
                &mut diags,
            );
            let (listed, _) = diags.into_parts();
            let raised: Vec<&str> = listed.iter().map(|d| d.message.as_str()).collect();
            let expected = format!(
                "node `urn:n` writes `S231:{term}` twice, as `S231:{term}` and as `{}`; a \
                 property must have exactly one spelling",
                by_iri(term)
            );
            assert_eq!(raised, [expected.as_str()], "{term}");
            assert_eq!((written(&node), format!("{node:?}")), before, "{term}");
        }
    }
}
