//! What the reader still refuses of a value it holds as text (issue #875): holding the text in
//! place of the parsed value moves no check. The value budget is counted before the parse, the
//! nesting limit is the parse's own, a repeated key keeps its last value, and the resolver reads
//! every key of a holder as it read the map's.

use oce_diag::DiagCode;

use crate::dto::{Context, CxfValue, TermAttr};
use crate::{
    CxfError, MAX_DOCUMENT_JSON_VALUES, ResolveOptions, import_cxf, parse_document, write_document,
};

const CONTEXT: &str = r#""@context":{"S231":"http://data.ashrae.org/S231#"}"#;

/// A document of `nodes`.
fn document(nodes: &str) -> Vec<u8> {
    format!(r#"{{{CONTEXT},"@graph":[{nodes}]}}"#).into_bytes()
}

/// The diagnostics a refused import carries.
fn refused(bytes: &[u8]) -> Vec<oce_diag::Diagnostic> {
    match import_cxf(bytes, &ResolveOptions::default()) {
        Err(CxfError::Validation(diagnostics)) => diagnostics,
        other => panic!("refused with diagnostics: {:?}", other.map(|_| ())),
    }
}

/// Every position the reader holds a value as text in, each a document with `value` there:
/// a node's key, the document's key, a reference's key, a typed literal's key, the extra key of
/// a term's typed literal and of its IRI node, a term of no modeled shape, and the `@context`'s
/// member and element. With each, the levels of nesting above `value`.
fn positions(value: &str) -> Vec<(&'static str, usize, Vec<u8>)> {
    let node = |members: &str| document(&format!(r#"{{"@id":"urn:n",{members}}}"#));
    vec![
        ("a node's key", 3, node(&format!(r#""x":{value}"#))),
        (
            "the document's key",
            1,
            format!(r#"{{{CONTEXT},"@graph":[],"x":{value}}}"#).into_bytes(),
        ),
        (
            "a reference's key",
            4,
            node(&format!(r#""S231:hasInput":{{"@id":"urn:p","x":{value}}}"#)),
        ),
        (
            "a listed reference's key",
            5,
            node(&format!(
                r#""S231:hasInput":[{{"@id":"urn:p","x":{value}}}]"#
            )),
        ),
        (
            "a typed literal's key",
            4,
            node(&format!(
                r#""S231:value":{{"@value":"1","@type":"t","x":{value}}}"#
            )),
        ),
        (
            "a term's typed literal",
            4,
            node(&format!(
                r#""S231:unit":{{"@value":"K","@type":"t","x":{value}}}"#
            )),
        ),
        (
            "a term's IRI node",
            4,
            node(&format!(r#""S231:quantity":{{"@id":"q","x":{value}}}"#)),
        ),
        (
            "a term of no modeled shape",
            3,
            node(&format!(r#""S231:displayUnit":{value}"#)),
        ),
        (
            "a term object of no modeled shape",
            4,
            node(&format!(r#""S231:displayUnit":{{"x":{value}}}"#)),
        ),
        (
            "the @context's member",
            2,
            format!(r#"{{"@context":{{"x":{value}}},"@graph":[]}}"#).into_bytes(),
        ),
        (
            "the @context's element",
            2,
            format!(r#"{{"@context":[{value}],"@graph":[]}}"#).into_bytes(),
        ),
    ]
}

#[test]
fn a_held_value_nests_as_deep_as_the_parse_reads_and_no_deeper() {
    // `serde_json` reads 127 levels. A value held as text is read through the same deserializer,
    // level by level, so the limit holds in every position: the deepest value that reads, and
    // one level more, which is refused by the parse with nothing kept.
    for (name, above, _) in positions("0") {
        let nested = |depth: usize| format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
        let fits = positions(&nested(127 - above))
            .into_iter()
            .find(|(position, ..)| *position == name)
            .expect("the position")
            .2;
        let read = parse_document(&fits).unwrap_or_else(|error| panic!("{name}: {error}"));
        // And it is written back as it was read.
        let written = write_document(&read).expect("writes");
        let again = parse_document(&written).expect("the written document reads");
        assert_eq!(write_document(&again).expect("writes"), written, "{name}");
        let past = positions(&nested(128 - above))
            .into_iter()
            .find(|(position, ..)| *position == name)
            .expect("the position")
            .2;
        match parse_document(&past) {
            Err(CxfError::Json(error)) => {
                assert!(
                    error.to_string().contains("recursion limit"),
                    "{name}: {error}"
                );
            }
            other => panic!("{name}: {:?}", other.map(|_| ())),
        }
    }
}

#[test]
fn the_value_budget_counts_every_written_value_though_the_text_keeps_one_a_key() {
    // One key written past the budget's number of times, in every position: the text would keep
    // one member, and the import refuses the document before it reads any.
    let repeated = format!(
        "{{{}}}",
        vec![r#""k":0"#; MAX_DOCUMENT_JSON_VALUES + 1].join(",")
    );
    for (name, _, bytes) in positions(&repeated) {
        let diagnostics = refused(&bytes);
        assert_eq!(diagnostics.len(), 1, "{name}: {diagnostics:?}");
        assert_eq!(
            diagnostics[0].code,
            DiagCode::ResourceLimitExceeded,
            "{name}"
        );
        assert!(
            diagnostics[0].message.contains("values as plain JSON"),
            "{name}: {}",
            diagnostics[0].message
        );
    }
    // Under the budget the same shape reads, and holds the last value of the key alone.
    let few = r#"{"k":0,"k":[1],"j":2,"k":{"b":1,"a":2,"b":3}}"#;
    for (name, _, bytes) in positions(few) {
        let read = parse_document(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
        let written = String::from_utf8(write_document(&read).expect("writes")).expect("utf-8");
        assert!(
            written.contains(r#"{"j":2,"k":{"a":2,"b":3}}"#),
            "{name}: {written}"
        );
    }
}

#[test]
fn a_scoped_context_is_seen_under_any_spelling_of_its_key() {
    // `@context` on a holder is refused as a scoped context. The key is compared as the document
    // means it, after JSON unescaping, in every position the resolver checks: an escaped
    // spelling is the same key, and a repeated key whose last value is the context is one too.
    for key in [r#""@context""#, r#""@\u0063ontext""#, r#""\u0040context""#] {
        let scoped = format!(r#"{key}:{{"x":"urn:x#"}}"#);
        for (name, members) in [
            ("a node", scoped.clone()),
            (
                "a reference",
                format!(r#""S231:hasInput":{{"@id":"urn:p",{scoped}}}"#),
            ),
            (
                "a typed literal",
                format!(r#""S231:value":{{"@value":"1","@type":"t",{scoped}}}"#),
            ),
            (
                "a listed typed literal",
                format!(r#""S231:value":[0,{{"@value":"1","@type":"t",{scoped}}}]"#),
            ),
            (
                "a term's typed literal",
                format!(r#""S231:unit":{{"@value":"K","@type":"t",{scoped}}}"#),
            ),
            (
                "a term's IRI node",
                format!(r#""S231:unit":{{"@id":"urn:u",{scoped}}}"#),
            ),
            (
                "a term of no modeled shape",
                format!(r#""S231:unit":{{"a":1,{scoped},"b":2}}"#),
            ),
        ] {
            let bytes = document(&format!(r#"{{"@id":"urn:n",{members}}}"#));
            let diagnostics = refused(&bytes);
            assert!(
                diagnostics.iter().any(|diagnostic| {
                    diagnostic.code == DiagCode::NonSubsetConstruct
                        && diagnostic.message.contains("@context")
                }),
                "{name}, {key}: {diagnostics:?}"
            );
        }
    }
    // A `@context` deeper inside a held value is not a holder's key, as before: only the value
    // of a term of no modeled shape is looked into, one level.
    let read = parse_document(&document(
        r#"{"@id":"urn:n","x":{"@context":{"a":"urn:a#"}}}"#,
    ))
    .expect("reads");
    assert!(!read.graph[0].other.contains_key("@context"));
    assert!(read.graph[0].other.contains_key("x"));
}

#[test]
fn a_holders_keys_reach_the_resolver_unescaped_and_unseen_characters_are_refused() {
    // A node's other keys are read by the resolver for invisible characters and near misses of a
    // modeled key (issues #691 and #856 to #865). Held as text members, the keys are what they
    // were: unescaped, so a zero-width space written as an escape is found.
    for key in ["S231:va\u{200b}lue", r"S231:va\u200blue"] {
        let bytes = document(&format!(r#"{{"@id":"urn:n","{key}":1}}"#));
        let diagnostics = refused(&bytes);
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.code == DiagCode::MalformedDocument
                    && diagnostic.message.contains("U+200B")
            }),
            "{key}: {diagnostics:?}"
        );
    }
    // A reference's other key is refused by name.
    let diagnostics = refused(&document(
        r#"{"@id":"urn:n","S231:hasInput":{"@id":"urn:p","z":{"b":1},"\u0061":[1,2]}}"#,
    ));
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.code == DiagCode::NonSubsetConstruct
                && diagnostic.message.contains("the keys `a`, `z`")
        }),
        "{diagnostics:?}"
    );
}

#[test]
fn a_term_takes_the_arm_its_members_give_whatever_else_it_holds() {
    // The arm is chosen from `@value`, `@type` and `@id` written once as strings; the rest is
    // kept as members, or the whole object as text when no arm fits.
    let term = |text: &str| -> TermAttr { serde_json::from_str(text).expect("a term reads") };
    let TermAttr::Typed {
        value,
        datatype,
        extra,
    } = term(r#"{"z":{"b":1,"a":2},"@type":"t","@value":"K\n","a":1.0}"#)
    else {
        panic!("a typed literal");
    };
    assert_eq!((value.as_str(), datatype.as_str()), ("K\n", "t"));
    assert_eq!(extra.to_object().as_str(), r#"{"a":1.0,"z":{"a":2,"b":1}}"#);
    let TermAttr::Iri { id, extra } = term(r#"{"@id":"\u0075nit:K","@value":7}"#) else {
        panic!("an IRI node");
    };
    assert_eq!(id, "unit:K");
    assert_eq!(extra.to_object().as_str(), r#"{"@value":7}"#);
    // With nothing else written, nothing is held for the other keys.
    let TermAttr::Iri { extra, .. } = term(r#"{"@id":"unit:K"}"#) else {
        panic!("an IRI node");
    };
    assert_eq!(extra, crate::JsonMembers::new());
    for (text, held) in [
        // `@id` written twice, `@value` no string, `@type` missing: no arm.
        (r#"{"@id":"a","@id":"b"}"#, r#"{"@id":"b"}"#),
        (r#"{"@value":1,"@type":"t"}"#, r#"{"@type":"t","@value":1}"#),
        (r#"{"@value":"K"}"#, r#"{"@value":"K"}"#),
        (r#"{"b":1,"a":[ 1 , 2 ]}"#, r#"{"a":[1,2],"b":1}"#),
        ("{}", "{}"),
        ("[ 1 , {\"b\":1,\"a\":2} ]", r#"[1,{"a":2,"b":1}]"#),
        ("1e2", "100.0"),
        ("-0", "-0.0"),
        ("18446744073709551615", "18446744073709551615"),
        ("true", "true"),
        ("null", "null"),
    ] {
        let TermAttr::Other(other) = term(text) else {
            panic!("{text}: no modeled shape");
        };
        assert_eq!(other.as_str(), held, "{text}");
    }
}

#[test]
fn a_typed_literal_and_the_context_hold_their_members_as_text() {
    let value: CxfValue = serde_json::from_str(
        r#"{"@language":"en","@value":"1","x":{"b":[1e0],"a":null},"@type":"t","x":{"d":1,"c":2}}"#,
    )
    .expect("reads");
    let CxfValue::Typed(typed) = value else {
        panic!("a typed literal");
    };
    assert_eq!(
        typed.extra.to_object().as_str(),
        r#"{"@language":"en","x":{"c":2,"d":1}}"#
    );
    let map: Context =
        serde_json::from_str(r#"{"b":{"@id":"urn:b#","@type":"@id"},"a":"urn:a#","b":"urn:b#"}"#)
            .expect("reads");
    let Context::Map(members) = &map else {
        panic!("a map");
    };
    assert_eq!(
        members.to_object().as_str(),
        r#"{"a":"urn:a#","b":"urn:b#"}"#
    );
    let list: Context =
        serde_json::from_str(r#"[ {"b":"urn:b#","a":"urn:a#"}, "http://x/", 1.0, null ]"#)
            .expect("reads");
    let Context::List(entries) = &list else {
        panic!("a list");
    };
    let held: Vec<&str> = entries.iter().map(crate::JsonText::as_str).collect();
    assert_eq!(
        held,
        [
            r#"{"a":"urn:a#","b":"urn:b#"}"#,
            r#""http://x/""#,
            "1.0",
            "null"
        ]
    );
}
