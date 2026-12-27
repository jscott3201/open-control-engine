//! A member written twice in one object, anywhere in a document, is refused by the parse with a
//! `malformed-document` error that names the key, its count and where it is (issues #898 and
//! #899). Until then the reader kept the last: a `@context` that bound one term to two IRIs read
//! the term as the second, and a key written twice in a value kept its last value.
//!
//! Each refusal is the same through `parse_document` and through `import_cxf`, and the parse
//! errors a repeat met before (a modeled key, a reference's `@id`, `@context` or `@graph` written
//! twice, a typed literal's `@value`) come first, unchanged.

use oce_cxf::{CxfError, ResolveOptions, import_cxf, parse_document};
use oce_diag::{DiagCode, Diagnostic};

const CONNECTOR_ATTRS: &str = include_str!("fixtures/connector_attrs.jsonld");
const PORT: &str = "http://example.org#A.con.y";
const PARAMETER: &str = "http://example.org#A.con.k";
const CONSTANT: &str = "http://example.org#A.con";
const MAX: &str = "http://data.ashrae.org/S231#max";
const MIN: &str = "http://data.ashrae.org/S231#min";

/// The fixture's `@context` map, which the cases write into.
const CONTEXT: &str = r#""base": "http://example.org#""#;

/// What every message about a repeat in an object other than a node's own keys ends with.
const ONCE: &str =
    "; an object may write a key once, and a repeat would silently keep only one of the values";

/// A diagnostic's code, subject and message.
type Triple = (DiagCode, Option<String>, String);

fn triple(diagnostic: &Diagnostic) -> Triple {
    (
        diagnostic.code,
        diagnostic.subject.as_deref().map(str::to_owned),
        diagnostic.message.clone(),
    )
}

/// The fixture with each `(text, replacement)` made, each text found once.
fn edited(edits: &[(&str, &str)]) -> Vec<u8> {
    let mut text = CONNECTOR_ATTRS.to_owned();
    for (from, to) in edits {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    text.into_bytes()
}

/// The fixture with `member` (raw text, which may repeat a key) written first on the node `id`.
fn on_node(id: &str, member: &str) -> Vec<u8> {
    let from = format!(r#""@id": "{id}","#);
    let to = format!(r#""@id": "{id}", {member},"#);
    edited(&[(&from, &to)])
}

/// The diagnostics `doc` is refused with by the parse, which `import_cxf` refuses it with too.
fn refused(doc: &[u8]) -> Vec<Triple> {
    let parsed = match parse_document(doc) {
        Err(CxfError::Validation { diagnostics, .. }) => diagnostics,
        other => panic!(
            "the parse refuses the repeat: {:?}",
            other.map(|_| ()).map_err(|e| e.to_string())
        ),
    };
    match import_cxf(doc, &ResolveOptions::default()) {
        Err(CxfError::Validation {
            diagnostics: imported,
            ..
        }) => assert_eq!(imported, parsed),
        other => panic!("the import refuses it alike: {:?}", other.map(|_| ())),
    }
    parsed.iter().map(triple).collect()
}

/// The parse error `doc` is refused with, which `import_cxf` refuses it with too.
fn parse_error(doc: &[u8]) -> String {
    let Err(CxfError::Json { source: error, .. }) = parse_document(doc) else {
        panic!("a parse error");
    };
    let Err(CxfError::Json {
        source: imported, ..
    }) = import_cxf(doc, &ResolveOptions::default())
    else {
        panic!("the import refuses it alike");
    };
    assert_eq!(imported.to_string(), error.to_string());
    error.to_string()
}

/// The import's outcome, rendered: the model and its diagnostics, or the error.
fn outcome(doc: &[u8]) -> String {
    match import_cxf(doc, &ResolveOptions::default()) {
        Ok((graph, report)) => format!("ok {graph:?}\n{:?}", report.diagnostics),
        Err(error) => format!("err {error:?}"),
    }
}

/// The refusal of a term bound `count` times in one map of the `@context`.
fn term_twice(term: &str, count: usize) -> Triple {
    (
        DiagCode::MalformedDocument,
        Some(term.to_owned()),
        format!(
            "a map of the `@context` binds the term `{term}` {count} times; a map may bind a term \
             once, and a repeat would silently keep only one of the bindings"
        ),
    )
}

/// The refusal of `key` written `count` times in an object in the value of `held` on `node`.
fn under_node_key(node: &str, held: &str, key: &str, count: usize) -> Triple {
    (
        DiagCode::MalformedDocument,
        Some(node.to_owned()),
        format!(
            "an object in the value of the node's key `{held}` writes the key `{key}` {count} \
             times{ONCE}"
        ),
    )
}

/// The issue's document: `lo` bound in the `@context` to `first` and then to `second`, and
/// written on the port with the value 5.0 in place of its `S231:min`.
fn bound_twice(first: &str, second: &str, list: bool) -> Vec<u8> {
    let terms = format!(r#"{CONTEXT}, "lo": "{first}", "lo": "{second}""#);
    let mut edits = vec![
        (CONTEXT, terms.as_str()),
        (r#""S231:min": 0.0,"#, r#""lo": 5.0,"#),
    ];
    if list {
        edits.push((r#""@context": {"#, r#""@context": [{"#));
        edits.push(("},\n  \"@graph\"", "}],\n  \"@graph\""));
    }
    edited(&edits)
}

#[test]
fn a_term_bound_twice_in_the_context_is_refused_in_either_order() {
    // The issue's probe loaded with `min` = 5.0 (the last binding); either order, the map or
    // one map of a list, is now one refusal naming the term.
    for list in [false, true] {
        for (first, second) in [(MAX, MIN), (MIN, MAX)] {
            assert_eq!(
                refused(&bound_twice(first, second, list)),
                [term_twice("lo", 2)],
                "{first} then {second}, list {list}"
            );
        }
    }
}

#[test]
fn a_term_bound_twice_to_one_iri_or_under_an_escaped_spelling_is_refused_too() {
    assert_eq!(
        refused(&bound_twice(MIN, MIN, false)),
        [term_twice("lo", 2)]
    );
    // `\u006c` is `l`: after unescaping the keys are one, compared byte for byte.
    let escaped = edited(&[(
        CONTEXT,
        &format!(r#"{CONTEXT}, "\u006co": "{MAX}", "lo": "{MIN}", "l\u006f": "{MAX}""#),
    )]);
    assert_eq!(refused(&escaped), [term_twice("lo", 3)]);
    assert_eq!(
        String::from_utf8(escaped)
            .expect("text")
            .matches(r"\u006")
            .count(),
        2,
        "written as escapes"
    );
    // A term that differs by a Unicode normalization only is another term, and no repeat: `ö`
    // precomposed (U+00F6) and as `o` with a combining diaeresis (U+0308).
    let composed = edited(&[(
        CONTEXT,
        &format!(r#"{CONTEXT}, "l\u00f6": "{MAX}", "lo\u0308": "{MIN}""#),
    )]);
    assert!(
        parse_document(&composed).is_ok(),
        "two spellings of one character"
    );
    assert_eq!(
        String::from_utf8(composed)
            .expect("text")
            .matches(r"\u")
            .count(),
        2,
        "written as escapes"
    );
}

#[test]
fn a_term_bound_in_two_maps_of_a_context_list_is_no_repeat_and_the_import_refuses_a_rebinding() {
    // Two maps of a list are two objects, so the parse reads the document. JSON-LD 1.1 lets the
    // later binding win, so `lo` read as `min`; the import refuses a term bound to two different
    // IRIs that way, in either order (issue #902), and not as a repeat.
    let refusal = |term: &str, first: usize, later: usize| {
        vec![(
            DiagCode::NonSubsetConstruct,
            Some(term.to_owned()),
            format!(
                "@context term `{term}` is bound in entry {first} of the `@context` list and to a \
                 different IRI in entry {later}; JSON-LD 1.1 lets the later map replace the \
                 binding, which this engine does not read, because the last map of the list would \
                 then decide what the term means; bind the term in one map, or to the same IRI in \
                 each"
            ),
        )]
    };
    let imported = |doc: &[u8]| match import_cxf(doc, &ResolveOptions::default()) {
        Err(CxfError::Validation { diagnostics, .. }) => {
            diagnostics.iter().map(triple).collect::<Vec<_>>()
        }
        other => panic!("the import refuses the rebinding: {:?}", other.map(|_| ())),
    };
    for (first, second) in [(MAX, MIN), (MIN, MAX)] {
        let later = edited(&[
            (r#""@context": {"#, r#""@context": [{"#),
            (
                "},\n  \"@graph\"",
                &format!("}}, {{\"lo\": \"{first}\"}}, {{\"lo\": \"{second}\"}}],\n  \"@graph\""),
            ),
            (r#""S231:min": 0.0,"#, r#""lo": 5.0,"#),
        ]);
        assert!(parse_document(&later).is_ok(), "no repeat");
        assert_eq!(
            imported(&later),
            refusal("lo", 1, 2),
            "{first} then {second}"
        );
    }
    // `S231` bound to a foreign namespace in one map and to its own in the next, in either order,
    // is refused as rebound and only so: the namespace is judged on a context nothing else
    // refused.
    let rebound = |first: &str, second: &str| {
        edited(&[
            (
                r#""S231": "http://data.ashrae.org/S231#","#,
                &format!(r#""S231": "{first}","#),
            ),
            (r#""@context": {"#, r#""@context": [{"#),
            (
                "},\n  \"@graph\"",
                &format!("}}, {{\"S231\": \"{second}\"}}],\n  \"@graph\""),
            ),
        ])
    };
    let (foreign, own) = (
        "http://example.org/foreign#",
        "http://data.ashrae.org/S231#",
    );
    for (first, second) in [(foreign, own), (own, foreign)] {
        let doc = rebound(first, second);
        assert!(parse_document(&doc).is_ok(), "no repeat");
        assert_eq!(
            imported(&doc),
            refusal("S231", 0, 1),
            "{first} then {second}"
        );
    }
    // Bound again to the same IRI, `S231` loads as the fixture does.
    assert!(outcome(CONNECTOR_ATTRS.as_bytes()).starts_with("ok "));
    assert_eq!(
        outcome(&rebound(own, own)),
        outcome(CONNECTOR_ATTRS.as_bytes())
    );
}

#[test]
fn a_repeat_inside_a_term_definition_is_refused_in_a_map_and_in_a_list() {
    let definition = format!(r#"{CONTEXT}, "lo": {{"@id": "{MAX}", "@id": "{MIN}"}}"#);
    let in_map = edited(&[(CONTEXT, &definition)]);
    assert_eq!(
        refused(&in_map),
        [(
            DiagCode::MalformedDocument,
            Some("lo".to_owned()),
            format!(
                "an object in the definition of the `@context` term `lo` writes the key `@id` 2 \
                 times{ONCE}"
            )
        )]
    );
    let in_list = edited(&[
        (CONTEXT, &definition),
        (r#""@context": {"#, r#""@context": [{"#),
        ("},\n  \"@graph\"", "}],\n  \"@graph\""),
    ]);
    assert_eq!(
        refused(&in_list),
        [(
            DiagCode::MalformedDocument,
            None,
            format!(
                "an object in entry 0 of the `@context` list writes the key `@id` 2 times{ONCE}"
            )
        )]
    );
}

#[test]
fn a_key_written_twice_at_the_top_level_or_in_a_top_level_value_is_refused() {
    let top = edited(&[(r#""@graph": ["#, r#""x": 1, "x": 2, "@graph": ["#)]);
    assert_eq!(
        refused(&top),
        [(
            DiagCode::MalformedDocument,
            None,
            format!("the document writes the top-level key `x` 2 times{ONCE}")
        )]
    );
    let nested = edited(&[(r#""@graph": ["#, r#""x": {"a": 1, "a": 2}, "@graph": ["#)]);
    assert_eq!(
        refused(&nested),
        [(
            DiagCode::MalformedDocument,
            None,
            format!(
                "an object in the value of the document's key `x` writes the key `a` 2 times{ONCE}"
            )
        )]
    );
}

/// `inner` nested `depth` objects deep under the key `n`: the outermost object is the first.
fn nested(depth: usize, inner: &str) -> String {
    format!(
        "{}{inner}{}",
        r#"{"n":"#.repeat(depth - 1),
        "}".repeat(depth - 1)
    )
}

#[test]
fn a_repeat_in_a_value_no_field_models_is_refused_at_every_depth() {
    // The document's object, its `@graph` and the node take three of the parse's 127 levels:
    // the value may nest 124 deep.
    for (value, depth) in [
        (r#"{"a": 1, "a": 2}"#.to_owned(), 1),
        (r#"{"y": {"a": 1, "a": 2}}"#.to_owned(), 2),
        (r#"[0, [{"a": 1, "a": 2}]]"#.to_owned(), 3),
        (nested(124, r#"{"a": 1, "a": 2}"#), 124),
    ] {
        assert_eq!(
            refused(&on_node(PORT, &format!(r#""x": {value}"#))),
            [under_node_key(PORT, "x", "a", 2)],
            "{depth}"
        );
    }
    // One level more and the parse refuses the depth first, as before.
    let past = on_node(
        PORT,
        &format!(r#""x": {}"#, nested(125, r#"{"a": 1, "a": 2}"#)),
    );
    assert!(
        parse_error(&past).starts_with("recursion limit exceeded"),
        "{}",
        parse_error(&past)
    );
}

#[test]
fn a_typed_literals_or_a_references_other_key_written_twice_is_refused() {
    let literal = edited(&[(
        r#""@type": "http://www.w3.org/2001/XMLSchema#double" } },"#,
        r#""@type": "http://www.w3.org/2001/XMLSchema#double", "k": 1, "k": 2 } },"#,
    )]);
    assert_eq!(
        refused(&literal),
        [under_node_key(PARAMETER, "S231:value", "k", 2)]
    );
    let reference = edited(&[(
        r#""S231:hasParameter": { "@id": "http://example.org#A.con.k" },"#,
        r#""S231:hasParameter": { "@id": "http://example.org#A.con.k", "k": 1, "k": 2 },"#,
    )]);
    assert_eq!(
        refused(&reference),
        [under_node_key(CONSTANT, "S231:hasParameter", "k", 2)]
    );
    // A unit written as an object that repeats its `@value`, which the resolver refused as a
    // term of no shape.
    let unit = edited(&[(
        r#""S231:unit": "K","#,
        r#""S231:unit": {"@value": "K", "@value": "degC", "@type": "t"},"#,
    )]);
    assert_eq!(
        refused(&unit),
        [under_node_key(PORT, "S231:unit", "@value", 2)]
    );
}

#[test]
fn a_nodes_own_key_written_twice_is_refused_with_the_node_as_subject() {
    let own = |node: &str| {
        (
            DiagCode::MalformedDocument,
            Some(node.to_owned()),
            format!(
                "node `{node}` writes the key `x` 3 times; a key may appear once per node, and a \
                 repeat would silently keep only one of the values"
            ),
        )
    };
    assert_eq!(
        refused(&on_node(PORT, r#""x": 1, "x": 2, "x": 3"#)),
        [own(PORT)]
    );
    // A node with no `@id` is named by its position, and one whose `@id` comes after the repeat
    // by that `@id`.
    let unnamed = edited(&[(
        "\"@type\": \"S231:RealOutput\",\n      \"S231:isOfDataType\": { \"@id\": \"S231:Real\" } }\n  ]",
        "\"@type\": \"S231:RealOutput\",\n      \"S231:isOfDataType\": { \"@id\": \"S231:Real\" } },\n    \
         {\"x\": 1, \"x\": 2, \"x\": 3}, {\"y\": {\"a\": 1, \"a\": 2}, \"@id\": \"urn:late\"}\n  ]",
    )]);
    assert_eq!(
        refused(&unnamed),
        [own("@graph[5]"), under_node_key("urn:late", "y", "a", 2)]
    );
}

#[test]
fn a_nodes_own_long_or_hidden_key_is_quoted_as_an_excerpt_with_its_invisible_characters_escaped() {
    // A 1 MiB key behind a right-to-left override, written twice on a node: the message quoted it
    // whole and raw, over 1 MiB with the override in it, until issue #901.
    let long = format!("\\u202E{}", "k".repeat(1 << 20));
    let doc = on_node(PORT, &format!(r#""{long}": 1, "{long}": 2"#));
    let quoted = format!("\\u{{202E}}{}…", "k".repeat(58));
    let expected = (
        DiagCode::MalformedDocument,
        Some(PORT.to_owned()),
        format!(
            "node `{PORT}` writes the key `{quoted}` 2 times; a key may appear once per node, and \
             a repeat would silently keep only one of the values"
        ),
    );
    let diagnostics = refused(&doc);
    assert_eq!(diagnostics, [expected]);
    assert!(diagnostics[0].2.len() < 256, "{}", diagnostics[0].2.len());
    assert!(!diagnostics[0].2.contains('\u{202e}'));
    // A short key with no invisible character is named as written.
    let plain = on_node(PORT, r#""S231:Unit": "K", "S231:Unit": "degC""#);
    assert_eq!(
        refused(&plain)[0].2,
        format!(
            "node `{PORT}` writes the key `S231:Unit` 2 times; a key may appear once per node, \
             and a repeat would silently keep only one of the values"
        )
    );
}

#[test]
fn every_repeat_in_a_document_is_listed_sorted_by_subject() {
    let doc = edited(&[
        (
            CONTEXT,
            &format!(r#"{CONTEXT}, "lo": "{MIN}", "lo": "{MIN}""#),
        ),
        (
            r#""@graph": ["#,
            r#""z": [{"b": 1, "b": 2, "a": 0, "a": 1}], "@graph": ["#,
        ),
        (
            r#""S231:unit": "K","#,
            r#""S231:unit": "K", "p": {"q": 1, "q": 2}, "r": 1, "r": 2,"#,
        ),
    ]);
    assert_eq!(
        refused(&doc),
        [
            (
                DiagCode::MalformedDocument,
                None,
                format!(
                    "an object in the value of the document's key `z` writes the key `a` 2 times{ONCE}"
                )
            ),
            (
                DiagCode::MalformedDocument,
                None,
                format!(
                    "an object in the value of the document's key `z` writes the key `b` 2 times{ONCE}"
                )
            ),
            under_node_key(PORT, "p", "q", 2),
            (
                DiagCode::MalformedDocument,
                Some(PORT.to_owned()),
                format!(
                    "node `{PORT}` writes the key `r` 2 times; a key may appear once per node, \
                     and a repeat would silently keep only one of the values"
                )
            ),
            term_twice("lo", 2),
        ]
    );
}

#[test]
fn a_parse_error_comes_before_any_repeat_and_is_unchanged() {
    let pass_through = r#""x": {"a": 1, "a": 2}"#;
    for (edits, error) in [
        (
            vec![(
                r#""S231:unit": "K","#,
                r#""S231:unit": "K", "S231:unit": "K","#,
            )],
            "duplicate field `S231:unit`",
        ),
        (
            vec![(
                r#""@id": "http://example.org#A.yOut","#,
                r#""@id": "http://example.org#A.yOut", "@id": "http://example.org#A.yOut","#,
            )],
            "duplicate field `@id`",
        ),
        (
            vec![(
                r#""S231:hasParameter": { "@id": "http://example.org#A.con.k" },"#,
                r#""S231:hasParameter": { "@id": "http://example.org#A.con.k", "@id": "x" },"#,
            )],
            "duplicate field `@id`",
        ),
        (
            vec![(r#""@graph": ["#, r#""@context": {}, "@graph": ["#)],
            "duplicate field `@context`",
        ),
        (
            vec![(r#""@context": {"#, r#""@graph": [], "@context": {"#)],
            "duplicate field `@graph`",
        ),
        (
            vec![(
                r#"{ "@value": "2.0", "@type""#,
                r#"{ "@value": "2.0", "@value": "3.0", "@type""#,
            )],
            "data did not match any variant of untagged enum CxfValue",
        ),
    ] {
        // Alone, and after a repeat the parse records, written first in the document: the parse
        // error is returned either way.
        let mut with_repeat = edits.clone();
        let repeat = format!(r#""w": {{{pass_through}}}, "@context": {{"#);
        with_repeat.insert(0, (r#""@context": {"#, &repeat));
        for doc in [edited(&edits), edited(&with_repeat)] {
            let message = parse_error(&doc);
            assert!(message.starts_with(error), "{message}");
        }
    }
}
