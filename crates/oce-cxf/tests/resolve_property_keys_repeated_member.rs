//! A member written twice inside a modeled value, under a key written by its IRI and under its
//! compact key (issue #890; GitHub #882 for a term beside such a key). Each document is paired
//! with its compact twin and has its outcome: the same model and diagnostics, the same refusal,
//! or, where the compact spelling's parse refuses the value, the resolver-side twin of that
//! parse error. Until issue #890 the key written by its IRI kept the last of a repeated member
//! and loaded where its twin was refused.

use oce_cxf::{CxfError, ResolveOptions, export, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

const CONNECTOR_ATTRS: &str = include_str!("fixtures/connector_attrs.jsonld");
const S231_NS: &str = "http://data.ashrae.org/S231#";
const BLOCK: &str = "http://example.org#A";
const CONSTANT: &str = "http://example.org#A.con";
const PARAMETER: &str = "http://example.org#A.con.k";
const SOURCE_PORT: &str = "http://example.org#A.con.y";
const BOUNDARY_OUTPUT: &str = "http://example.org#A.yOut";
const STRING: &str = "http://www.w3.org/2001/XMLSchema#string";
const DOUBLE: &str = "http://www.w3.org/2001/XMLSchema#double";

/// The diagnostics `doc` is refused with.
fn refusal(doc: &[u8]) -> Vec<Diagnostic> {
    match import_cxf(doc, &ResolveOptions::default()) {
        Err(CxfError::Validation(diagnostics)) => diagnostics,
        other => panic!("the document is refused: {:?}", other.map(|_| ())),
    }
}

/// A diagnostic's code, subject and text.
fn triple(diagnostic: Diagnostic) -> (DiagCode, Option<String>, String) {
    (
        diagnostic.code,
        diagnostic.subject.as_deref().map(str::to_owned),
        diagnostic.message,
    )
}

/// The complete import outcome, rendered: the model and every diagnostic on success, the full
/// error on refusal.
fn outcome(doc: &[u8]) -> String {
    match import_cxf(doc, &ResolveOptions::default()) {
        Ok((graph, report)) => format!("ok {graph:?}\n{:?}", report.diagnostics),
        Err(error) => format!("err {error:?}"),
    }
}

/// The fixture, its `@context` binding `s` to the S231 namespace and `qudt` to the QUDT schema
/// as well.
fn fixture() -> Json {
    let mut doc: Json = serde_json::from_str(CONNECTOR_ATTRS).expect("the fixture is JSON");
    let context = doc["@context"].as_object_mut().expect("a context map");
    context.insert("s".into(), json!(S231_NS));
    context.insert("qudt".into(), json!("http://qudt.org/schema/qudt#"));
    doc
}

/// [`fixture`] with `remove` taken off the node `id` and `member` (raw `"key":value` text, which
/// may repeat a member) written on it: a `serde_json::Value` cannot hold a repeated member.
fn document(id: &str, remove: &str, member: &str) -> Vec<u8> {
    let mut doc = fixture();
    let node = doc["@graph"]
        .as_array_mut()
        .expect("a graph")
        .iter_mut()
        .find(|node| node["@id"] == id)
        .and_then(Json::as_object_mut)
        .expect("the node");
    if !remove.is_empty() {
        assert!(node.remove(remove).is_some(), "{id} writes {remove}");
    }
    node.insert("__splice__".into(), json!(0));
    let text = serde_json::to_string(&doc).expect("the fixture writes");
    assert_eq!(text.matches(r#""__splice__":0"#).count(), 1);
    text.replace(r#""__splice__":0"#, &format!("{member}\n"))
        .into_bytes()
}

/// `value` under `key`, the value on a line of its own: a parse error inside it is at the same
/// line and column under any key.
fn member(key: &str, value: &str) -> String {
    format!("\"{key}\":\n{value}")
}

/// Every key the term is read under besides its compact one: by IRI, through another prefix,
/// and the second spellings of `unit` and `displayUnit`.
fn aliases(term: &str) -> Vec<String> {
    let mut keys = vec![format!("{S231_NS}{term}"), format!("s:{term}")];
    match term {
        "unit" => keys.extend(["S231:hasUnit".to_owned(), "qudt:hasUnit".to_owned()]),
        "displayUnit" => keys.push("S231:hasDisplayUnit".to_owned()),
        _ => {}
    }
    keys
}

/// The parse error's message without its position, which is the document's.
fn without_position(error: &serde_json::Error) -> String {
    let message = error.to_string();
    let position = format!(" at line {} column {}", error.line(), error.column());
    message
        .strip_suffix(&position)
        .expect("a position")
        .to_owned()
}

/// How the twin of the compact document `compact` was read under `key`, `aliased`: refused as
/// it was, or read to the same model and diagnostics; a parse error of the compact spelling's is
/// refused as a value that does not fit, quoting the parse's message, with the node as subject,
/// unless the document's own parse refuses the twin too, with the same error. Returns whether
/// the twin was refused.
fn assert_twins(compact: &[u8], aliased: &[u8], id: &str, key: &str, case: &str) -> bool {
    match import_cxf(compact, &ResolveOptions::default()) {
        Err(CxfError::Json(error)) => {
            if let Err(CxfError::Json(twin)) = import_cxf(aliased, &ResolveOptions::default()) {
                assert_eq!(twin.to_string(), error.to_string(), "{case} under {key}");
                return true;
            }
            let raised: Vec<(DiagCode, Option<String>, String)> =
                refusal(aliased).into_iter().map(triple).collect();
            let expected = format!(
                "node `{id}` carries a modeled property written as `{key}` whose value does not \
                 fit the modeled field: {}",
                without_position(&error)
            );
            assert_eq!(
                raised,
                [(DiagCode::MalformedDocument, Some(id.to_owned()), expected)],
                "{case} under {key}"
            );
            true
        }
        compact_read => {
            let refused = compact_read.is_err();
            let rendered = match compact_read {
                Ok((graph, report)) => format!("ok {graph:?}\n{:?}", report.diagnostics),
                Err(error) => format!("err {error:?}"),
            };
            assert_eq!(outcome(aliased), rendered, "{case} under {key}");
            refused
        }
    }
}

/// One value written in place of a modeled term: the node, the member it replaces, the term and
/// the value, and what it is.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    String,
    &'static str,
);

fn cases() -> Vec<Case> {
    let typed = |value: &str, repeat: &str| {
        format!(r#"{{"@value":"{value}",{repeat},"@type":"{DOUBLE}"}}"#)
    };
    let mut cases: Vec<Case> = vec![
        // The issue's case, and every other member a term reads written twice.
        (
            SOURCE_PORT,
            "S231:unit",
            "unit",
            format!(r#"{{"@value":"K","@value":"degC","@type":"{STRING}"}}"#),
            "a unit's @value twice",
        ),
        (
            SOURCE_PORT,
            "S231:unit",
            "unit",
            format!(r#"{{"@value":"K","@type":"{STRING}","@type":"{STRING}"}}"#),
            "a unit's @type twice",
        ),
        (
            SOURCE_PORT,
            "S231:unit",
            "unit",
            r#"{"@id":"unit:K","@id":"unit:DEG_C"}"#.to_owned(),
            "a unit's @id twice",
        ),
        (
            SOURCE_PORT,
            "S231:unit",
            "unit",
            format!(r#"{{"@value":"K","@value":"K","@type":"{STRING}","@id":"unit:K"}}"#),
            "a unit's @value twice beside an @id",
        ),
        (
            SOURCE_PORT,
            "S231:quantity",
            "quantity",
            format!(
                r#"{{"@value":"ThermodynamicTemperature","@value":"Power","@type":"{STRING}"}}"#
            ),
            "a quantity's @value twice",
        ),
        (
            SOURCE_PORT,
            "S231:displayUnit",
            "displayUnit",
            r#"{"@id":"unit:DEG_C","@id":"unit:K"}"#.to_owned(),
            "a display unit's @id twice",
        ),
        // A typed literal: as the value, in a list, in a list in a list.
        (
            SOURCE_PORT,
            "S231:min",
            "min",
            typed("0.0", r#""@value":"1.0""#),
            "a bound's @value twice",
        ),
        (
            SOURCE_PORT,
            "S231:max",
            "max",
            typed("350.0", &format!(r#""@type":"{DOUBLE}""#)),
            "a bound's @type twice",
        ),
        (
            SOURCE_PORT,
            "",
            "nominal",
            typed("1.0", r#""@value":"2.0""#),
            "a nominal's @value twice",
        ),
        (
            PARAMETER,
            "S231:value",
            "value",
            typed("2.0", r#""@value":"3.0""#),
            "a parameter value's @value twice",
        ),
        (
            PARAMETER,
            "S231:value",
            "value",
            format!(
                "[{},[{}]]",
                typed("2.0", r#""a":0"#),
                typed("2.0", r#""@value":"3.0""#)
            ),
            "a typed literal's @value twice in a list in a list",
        ),
        // A reference's `@id`: as the value, and as a list element.
        (
            CONSTANT,
            "S231:hasParameter",
            "hasParameter",
            format!(r#"{{"@id":"{PARAMETER}","@id":"{PARAMETER}"}}"#),
            "a parameter reference's @id twice, the same",
        ),
        (
            CONSTANT,
            "S231:hasParameter",
            "hasParameter",
            format!(r#"{{"@id":"{PARAMETER}","@id":"{BOUNDARY_OUTPUT}"}}"#),
            "a parameter reference's @id twice, another",
        ),
        (
            CONSTANT,
            "S231:hasOutput",
            "hasOutput",
            format!(r#"{{"@id":"{SOURCE_PORT}","@id":"{SOURCE_PORT}"}}"#),
            "an output reference's @id twice",
        ),
        (
            BLOCK,
            "S231:containsBlock",
            "containsBlock",
            format!(r#"[{{"@id":"{CONSTANT}","@id":"{CONSTANT}"}}]"#),
            "a list element's @id twice",
        ),
        (
            SOURCE_PORT,
            "S231:isConnectedTo",
            "isConnectedTo",
            format!(r#"{{"@id":"{BOUNDARY_OUTPUT}","@id":"{BOUNDARY_OUTPUT}"}}"#),
            "a connection's @id twice",
        ),
        (
            SOURCE_PORT,
            "S231:isOfDataType",
            "isOfDataType",
            r#"{"@id":"S231:Real","@id":"S231:Real"}"#.to_owned(),
            "a data type's @id twice",
        ),
        // A repeat the readers keep the last of on both spellings: a reference's and a typed
        // literal's other keys, which the resolver refuses or reads alike.
        (
            CONSTANT,
            "S231:hasParameter",
            "hasParameter",
            format!(r#"{{"@id":"{PARAMETER}","k":1,"k":2}}"#),
            "a reference's other key twice",
        ),
        (
            SOURCE_PORT,
            "S231:min",
            "min",
            typed("0.0", r#""k":{"a":1,"a":2}"#),
            "a member twice inside a typed literal's other key",
        ),
        (
            SOURCE_PORT,
            "S231:displayUnit",
            "displayUnit",
            r#"{"@id":"unit:DEG_C","k":1,"k":2}"#.to_owned(),
            "a display unit's other key twice",
        ),
    ];
    // Each of the other three edges, written on the constant, and each scalar term, as an
    // object that repeats a member: no reader of theirs reads an object.
    for term in ["hasInput", "hasConstant", "hasInstance"] {
        cases.push((
            CONSTANT,
            "",
            term,
            r#"{"@id":"urn:a","@id":"urn:b"}"#.to_owned(),
            "an edge's @id twice",
        ));
    }
    for term in [
        "label",
        "accessSpecifier",
        "isFinal",
        "isArray",
        "numberDimensions",
        "sizeOfDimensions",
        "hasFmuPath",
        "isConditionalComponent",
        "conditionalExpression",
        "isReplaceable",
    ] {
        cases.push((
            SOURCE_PORT,
            "",
            term,
            r#"{"a":1,"a":2}"#.to_owned(),
            "a scalar written as an object that repeats a member",
        ));
    }
    cases
}

#[test]
fn a_repeated_member_under_a_key_written_by_its_iri_is_read_as_under_its_compact_key() {
    let (mut twins, mut loaded) = (0, Vec::new());
    for (id, remove, term, value, case) in cases() {
        let compact = document(id, remove, &member(&format!("S231:{term}"), &value));
        for key in aliases(term) {
            let aliased = document(id, remove, &member(&key, &value));
            if !assert_twins(&compact, &aliased, id, &key, case) {
                loaded.push(format!("{case} under {key}"));
            }
            twins += 1;
        }
    }
    // Every case is refused under every key but one, which loads under every key as under the
    // compact one: a typed literal keeps the last of a member repeated inside a key no field
    // models, wherever it is written (the pass-through finding of issue #890, not changed here).
    assert_eq!(twins, 76);
    let inside = "a member twice inside a typed literal's other key";
    assert_eq!(
        loaded,
        [
            format!("{inside} under {S231_NS}min"),
            format!("{inside} under s:min")
        ]
    );
}

#[test]
fn the_issues_unit_is_refused_by_its_iri_with_the_compact_spellings_diagnostic() {
    let value = format!(r#"{{"@value":"K","@value":"degC","@type":"{STRING}"}}"#);
    let expected = "S231:unit is not a string, typed literal, or IRI node — malformed term";
    for key in ["S231:unit".to_owned(), format!("{S231_NS}unit")] {
        let doc = document(SOURCE_PORT, "S231:unit", &format!(r#""{key}":{value}"#));
        let raised: Vec<(DiagCode, Option<String>, String)> =
            refusal(&doc).into_iter().map(triple).collect();
        assert_eq!(
            raised,
            [(
                DiagCode::MalformedDocument,
                Some(SOURCE_PORT.to_owned()),
                expected.to_owned()
            )],
            "{key}"
        );
    }
}

#[test]
fn a_term_with_a_repeated_member_is_refused_with_or_without_an_alias_beside_it() {
    // A term whose `@value`, `@type` or `@id` is written twice is no typed literal and no IRI
    // node, and is refused. Until GitHub #882 the same term loaded when its node also wrote any
    // modeled key by its IRI: renaming that key re-read the whole node from what it writes,
    // where the term has each member once.
    let cases = [
        (
            "unit",
            format!(r#"{{"@value":"K","@value":"K","@type":"{STRING}"}}"#),
        ),
        (
            "quantity",
            format!(
                r#"{{"@value":"ThermodynamicTemperature","@type":"{STRING}","@type":"{STRING}"}}"#
            ),
        ),
        (
            "displayUnit",
            r#"{"@id":"unit:DEG_C","@id":"unit:DEG_C"}"#.to_owned(),
        ),
    ];
    for (term, repeated) in &cases {
        let compact = format!(r#""S231:{term}":{repeated}"#);
        let plain = document(SOURCE_PORT, &format!("S231:{term}"), &compact);
        let with_alias = document(
            SOURCE_PORT,
            &format!("S231:{term}"),
            &format!(r#"{compact},"{S231_NS}nominal":1.0"#),
        );
        let expected =
            format!("S231:{term} is not a string, typed literal, or IRI node — malformed term");
        for doc in [&plain, &with_alias] {
            let diagnostics = refusal(doc);
            assert_eq!(diagnostics.len(), 1, "{term}: {diagnostics:?}");
            assert_eq!(diagnostics[0].code, DiagCode::MalformedDocument);
            assert_eq!(diagnostics[0].message, expected);
            assert_eq!(diagnostics[0].subject.as_deref(), Some(SOURCE_PORT));
        }
    }
}

#[test]
fn a_value_nested_to_the_limit_under_a_key_written_by_its_iri_reads_as_its_twin() {
    // The document's object, its `@graph` and the node take three of the parse's 127 levels.
    // At the limit the value reads, and is refused as a term of no shape or a bound the port
    // cannot read under either key; one level past it the parse refuses both documents alike.
    for (term, remove) in [("unit", "S231:unit"), ("min", "S231:min")] {
        for depth in [124, 125] {
            let value = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
            let compact = document(
                SOURCE_PORT,
                remove,
                &member(&format!("S231:{term}"), &value),
            );
            let past = |doc: &[u8]| {
                matches!(
                    import_cxf(doc, &ResolveOptions::default()),
                    Err(CxfError::Json(ref error))
                        if error.to_string().starts_with("recursion limit exceeded")
                )
            };
            assert_eq!(past(&compact), depth == 125, "S231:{term} at {depth}");
            for key in aliases(term) {
                let aliased = document(SOURCE_PORT, remove, &member(&key, &value));
                assert!(assert_twins(&compact, &aliased, SOURCE_PORT, &key, "deep"));
                assert_eq!(past(&aliased), depth == 125, "{key} at {depth}");
            }
        }
    }
}

/// The fixture with `n` `Constant` blocks more in its block, as its own is: each block's output
/// port drives an output of the block of its own and writes `member` (raw text, which may repeat
/// a member).
fn with_constants(n: usize, member: &str) -> Vec<u8> {
    let mut doc = fixture();
    let graph = doc["@graph"].as_array_mut().expect("a graph");
    let (mut contained, mut outputs) = (Vec::new(), vec![json!({ "@id": BOUNDARY_OUTPUT })]);
    for i in 0..n {
        let block = format!("{BLOCK}.c{i}");
        let output = format!("{BLOCK}.o{i}");
        contained.push(json!({ "@id": block }));
        outputs.push(json!({ "@id": output }));
        graph.push(json!({
            "@id": block,
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
            "S231:hasParameter": { "@id": format!("{block}.k") },
            "S231:hasOutput": { "@id": format!("{block}.y") },
        }));
        graph.push(json!({
            "@id": format!("{block}.k"),
            "S231:value": { "@value": "2.0", "@type": DOUBLE },
        }));
        graph.push(json!({
            "@id": format!("{block}.y"),
            "@type": "S231:RealOutput",
            "S231:isOfDataType": { "@id": "S231:Real" },
            "S231:isConnectedTo": { "@id": output },
            "__splice__": 0,
        }));
        graph.push(json!({
            "@id": output,
            "@type": "S231:RealOutput",
            "S231:isOfDataType": { "@id": "S231:Real" },
        }));
    }
    let block = graph
        .iter_mut()
        .find(|node| node["@id"] == BLOCK)
        .and_then(Json::as_object_mut)
        .expect("the block");
    block["S231:containsBlock"]
        .as_array_mut()
        .expect("a list")
        .extend(contained);
    block.insert("S231:hasOutput".into(), Json::Array(outputs));
    let text = serde_json::to_string(&doc).expect("the document writes");
    text.replace(r#""__splice__":0"#, member).into_bytes()
}

#[test]
fn many_keys_written_by_their_iri_each_with_a_repeat_are_refused_as_their_twins_are() {
    // A term of no shape is refused on each port it is written on, under any key: one
    // diagnostic a port, the same list.
    let unit = format!(r#"{{"@value":"K","@value":"K","@type":"{STRING}"}}"#);
    let compact = refusal(&with_constants(200, &member("S231:unit", &unit)));
    assert_eq!(compact.len(), 200, "{:?}", &compact[..3]);
    assert!(compact.iter().all(|diagnostic| diagnostic.message
        == "S231:unit is not a string, typed literal, or IRI node — malformed term"));
    for key in aliases("unit") {
        let aliased = refusal(&with_constants(200, &member(&key, &unit)));
        assert_eq!(format!("{aliased:?}"), format!("{compact:?}"), "{key}");
    }
    // A bound the parse refuses ends the compact document's parse at the first; under a key
    // written by its IRI each port is refused as its value's twin, one diagnostic each, the
    // compact spelling's message and the key (echoed whole, as every refusal of the rewrite
    // echoes a key: issue #690).
    let min = format!(r#"{{"@value":"0","@value":"1","@type":"{DOUBLE}"}}"#);
    let Err(CxfError::Json(error)) = import_cxf(
        &with_constants(200, &member("S231:min", &min)),
        &ResolveOptions::default(),
    ) else {
        panic!("the compact spelling's parse refuses the bound");
    };
    for key in aliases("min") {
        let refused = refusal(&with_constants(200, &member(&key, &min)));
        assert_eq!(refused.len(), 200, "{key}");
        for (index, diagnostic) in refused.iter().enumerate() {
            let port = diagnostic.subject.as_deref().expect("a subject");
            assert!(
                port.starts_with(&format!("{BLOCK}.c")) && port.ends_with(".y"),
                "{index}: {port}"
            );
            assert_eq!(
                triple(diagnostic.clone()),
                (
                    DiagCode::MalformedDocument,
                    Some(port.to_owned()),
                    format!(
                        "node `{port}` carries a modeled property written as `{key}` whose \
                         value does not fit the modeled field: {}",
                        without_position(&error)
                    )
                )
            );
        }
    }
}

#[test]
fn every_modeled_term_on_one_node_written_by_its_iri_with_a_repeat_is_one_refusal() {
    // Every modeled term written by its IRI on one node, each holding a typed literal that
    // repeats `@value`: the compact spelling's parse refuses the first, and the rewrite reads
    // the node once, refused once, quoting that refusal and naming every key it moved.
    let value = r#"{"@value":"1","@value":"2","@type":"t"}"#;
    let mut terms = [
        "hasInput",
        "hasOutput",
        "hasParameter",
        "hasConstant",
        "containsBlock",
        "hasInstance",
        "isConnectedTo",
        "isOfDataType",
        "label",
        "accessSpecifier",
        "value",
        "min",
        "max",
        "nominal",
        "unit",
        "quantity",
        "displayUnit",
        "isFinal",
        "isArray",
        "numberDimensions",
        "sizeOfDimensions",
        "hasFmuPath",
        "isConditionalComponent",
        "conditionalExpression",
        "isReplaceable",
    ];
    terms.sort_unstable();
    let written = |key: &dyn Fn(&str) -> String| {
        let members: Vec<String> = terms.iter().map(|term| member(&key(term), value)).collect();
        let node = format!(r#"{{"@id":"urn:many",{}}}"#, members.join(","));
        let end = CONNECTOR_ATTRS.rfind(']').expect("the graph ends");
        format!(
            "{},{node}{}",
            CONNECTOR_ATTRS[..end].trim_end(),
            &CONNECTOR_ATTRS[end..]
        )
        .into_bytes()
    };
    let Err(CxfError::Json(error)) = import_cxf(
        &written(&|term| format!("S231:{term}")),
        &ResolveOptions::default(),
    ) else {
        panic!("the compact spelling's parse refuses the node");
    };
    let refused = refusal(&written(&|term| format!("{S231_NS}{term}")));
    assert_eq!(refused.len(), 1, "{refused:?}");
    let message = &refused[0].message;
    assert_eq!(refused[0].code, DiagCode::MalformedDocument);
    assert_eq!(refused[0].subject.as_deref(), Some("urn:many"));
    assert!(
        message.starts_with("node `urn:many` carries a modeled property written as `"),
        "{message}"
    );
    assert!(
        message.ends_with(&format!(
            "` whose value does not fit the modeled field: {}",
            without_position(&error)
        )),
        "{message}"
    );
    for term in terms {
        assert_eq!(
            message.matches(&format!("`{S231_NS}{term}`")).count(),
            1,
            "{term}"
        );
    }
}

#[test]
fn well_formed_values_under_keys_written_by_their_iri_load_and_export_as_their_twins() {
    let terms = [
        (SOURCE_PORT, "unit", json!("K")),
        (
            SOURCE_PORT,
            "quantity",
            json!({"@value": "ThermodynamicTemperature", "@type": STRING}),
        ),
        (SOURCE_PORT, "displayUnit", json!({"@id": "unit:DEG_C"})),
        (SOURCE_PORT, "min", json!(0.0)),
        (
            SOURCE_PORT,
            "max",
            json!({"@value": "350.0", "@type": DOUBLE}),
        ),
        (
            PARAMETER,
            "value",
            json!({"@value": "2.0", "@type": DOUBLE}),
        ),
        (CONSTANT, "hasParameter", json!({"@id": PARAMETER})),
        (
            SOURCE_PORT,
            "isConnectedTo",
            json!({"@id": BOUNDARY_OUTPUT}),
        ),
    ];
    for (id, term, value) in terms {
        let compact_key = format!("S231:{term}");
        let compact = document(id, &compact_key, &format!(r#""{compact_key}":{value}"#));
        let (compact_graph, _) =
            import_cxf(&compact, &ResolveOptions::default()).expect("the twin loads");
        let exported = export(&compact_graph).expect("the twin exports");
        for key in aliases(term) {
            let aliased = document(id, &compact_key, &format!(r#""{key}":{value}"#));
            assert_eq!(outcome(&aliased), outcome(&compact), "{key}");
            let (graph, _) = import_cxf(&aliased, &ResolveOptions::default()).expect("loads");
            assert_eq!(export(&graph).expect("exports"), exported, "{key}");
        }
    }
}
