//! A key written by its IRI is read as its compact spelling is, a member written twice included
//! (issue #890): for every modeled term and every place a repeat can sit, the rewrite gives the
//! node the compact spelling's node, or refuses it where the compact spelling's parse does.

use super::tests::authored;
use super::*;
use crate::TermAttr;

/// Values of every shape a modeled field reads, each with a member written twice somewhere in
/// it, and the well-formed controls beside them.
const VALUES: [(&str, &str); 19] = [
    (
        "a typed literal's @value",
        r#"{"@value":"1","@value":"2","@type":"t"}"#,
    ),
    (
        "a typed literal's @type",
        r#"{"@value":"1","@type":"t","@type":"u"}"#,
    ),
    ("an @id", r#"{"@id":"a","@id":"b"}"#),
    ("an @id beside a key", r#"{"@id":"a","@id":"b","k":1}"#),
    (
        "a typed literal's @value beside an @id",
        r#"{"@value":"K","@value":"K","@type":"t","@id":"x"}"#,
    ),
    (
        "a list element's @id",
        r#"[{"@id":"a"},{"@id":"a","@id":"b"}]"#,
    ),
    (
        "a list element's @value",
        r#"[{"@value":"1","@type":"t"},{"@value":"1","@value":"2","@type":"t"}]"#,
    ),
    (
        "a nested list's typed literal",
        r#"[[{"@value":"1","@value":"2","@type":"t"}]]"#,
    ),
    ("a reference's other key", r#"{"@id":"a","k":1,"k":2}"#),
    (
        "inside a reference's other key",
        r#"{"@id":"a","k":{"x":1,"x":2}}"#,
    ),
    (
        "a typed literal's other key",
        r#"{"@value":"1","@type":"t","k":1,"k":2}"#,
    ),
    (
        "inside a typed literal's other key",
        r#"{"@value":"1","@type":"t","k":{"x":1,"x":2}}"#,
    ),
    ("an object of no shape", r#"{"a":1,"a":2}"#),
    ("inside a list", r#"[{"a":1,"a":2}]"#),
    // Well-formed: read as the compact spelling reads them.
    ("a typed literal", r#"{"@value":"1","@type":"t"}"#),
    ("a reference", r#"{"@id":"a"}"#),
    ("a string", r#""K""#),
    ("a number", "1.50"),
    ("a list", r#"[{"@id":"a"},{"@id":"b","k":[{}]}]"#),
];

/// Every spelling the rewrite moves, by the key as written: each modeled term by its IRI, and
/// the second spellings of `unit` and `displayUnit`.
fn spellings() -> Vec<(String, &'static str)> {
    let mut keys: Vec<(String, &str)> = MODELED_TERMS
        .iter()
        .map(|term| (format!("{S231_CONTEXT_IRI}{term}"), *term))
        .collect();
    keys.push(("S231:hasUnit".to_owned(), "unit"));
    keys.push(("qudt:hasUnit".to_owned(), "unit"));
    keys.push(("http://qudt.org/schema/qudt/hasUnit".to_owned(), "unit"));
    keys.push(("S231:hasDisplayUnit".to_owned(), "displayUnit"));
    keys
}

fn written(node: &Node) -> String {
    serde_json::to_string(node).expect("the node writes")
}

/// Which arm a term field holds, which what a node writes does not show.
fn arms(node: &Node) -> [Option<&'static str>; 3] {
    [&node.unit, &node.quantity, &node.display_unit].map(|term| {
        term.as_deref().map(|term| match term {
            TermAttr::Bare(_) => "bare",
            TermAttr::Typed { .. } => "typed",
            TermAttr::Iri { .. } => "iri",
            TermAttr::Other(_) => "other",
        })
    })
}

/// The refusal of a value that does not fit, as [`rewrite`] words it.
fn does_not_fit(key: &str, message: &str) -> String {
    format!(
        "node `urn:n` carries a modeled property written as `{key}` whose value does not fit \
         the modeled field: {message}"
    )
}

#[test]
fn every_term_written_by_its_iri_reads_a_repeated_member_as_its_compact_spelling_does() {
    let (mut refused, mut read, mut other) = (0, 0, 0);
    for (key, term) in spellings() {
        for (place, value) in VALUES {
            let compact = serde_json::from_str::<Node>(&format!(
                r#"{{"@id":"urn:n","S231:{term}":{value}}}"#
            ));
            let text = format!(r#"{{"@id":"urn:n","{key}":{value}}}"#);
            let mut node: Node = serde_json::from_str(&text).expect("the node reads");
            let before = (written(&node), format!("{node:?}"));
            let graph = authored(&text);
            let mut diags = DiagnosticList::new();
            rewrite(
                &mut node,
                &[Alias {
                    key: key.clone(),
                    term,
                }],
                "urn:n",
                &mut |_| false,
                &|key| graph.value(0, key),
                &mut diags,
            );
            let (listed, _) = diags.into_parts();
            match compact {
                Ok(compact) => {
                    assert!(listed.is_empty(), "{key}, {place}: {listed:?}");
                    assert_eq!(written(&node), written(&compact), "{key}, {place}");
                    assert_eq!(
                        format!("{node:?}"),
                        format!("{compact:?}"),
                        "{key}, {place}"
                    );
                    assert_eq!(arms(&node), arms(&compact), "{key}, {place}");
                    read += 1;
                    other += usize::from(arms(&node).contains(&Some("other")));
                }
                Err(error) => {
                    // The parse error less its position, which is the compact document's.
                    let message = error.to_string();
                    let position = format!(" at line {} column {}", error.line(), error.column());
                    let message = message.strip_suffix(&position).expect("a position");
                    let raised: Vec<(DiagCode, Option<&str>, &str)> = listed
                        .iter()
                        .map(|d| (d.code, d.subject.as_deref(), d.message.as_str()))
                        .collect();
                    assert_eq!(
                        raised,
                        [(
                            DiagCode::MalformedDocument,
                            Some("urn:n"),
                            does_not_fit(&key, message).as_str()
                        )],
                        "{key}, {place}"
                    );
                    assert_eq!(
                        (written(&node), format!("{node:?}")),
                        before,
                        "{key}, {place}"
                    );
                    refused += 1;
                }
            }
        }
    }
    // 29 spellings × 19 values: 197 read, 354 refused, and 77 of the read held as a term of no
    // shape (seven spellings of a term, eleven values each), which the resolver refuses.
    assert_eq!((read, refused, other), (197, 354, 77));
}

#[test]
fn the_issues_unit_is_refused_by_its_iri_as_by_its_compact_key() {
    let value =
        r#"{"@value":"K","@value":"degC","@type":"http://www.w3.org/2001/XMLSchema#string"}"#;
    let key = format!("{S231_CONTEXT_IRI}unit");
    let text = format!(r#"{{"@id":"urn:n","{key}":{value}}}"#);
    let mut node: Node = serde_json::from_str(&text).expect("the node reads");
    // Held as text, the repeat is gone: `degC` is all the pass-through map shows.
    assert_eq!(
        node.other.get(&key).map(crate::JsonText::as_str),
        Some(r#"{"@type":"http://www.w3.org/2001/XMLSchema#string","@value":"degC"}"#)
    );
    let graph = authored(&text);
    let mut diags = DiagnosticList::new();
    let aliases = [Alias { key, term: "unit" }];
    rewrite(
        &mut node,
        &aliases,
        "urn:n",
        &mut |_| false,
        &|key| graph.value(0, key),
        &mut diags,
    );
    assert_eq!(diags.raised(), 0);
    assert!(node.other.is_empty());
    // No typed literal, as `S231:unit` reads it: the resolver refuses the term.
    assert!(matches!(node.unit.as_deref(), Some(TermAttr::Other(_))));
    let compact: Node = serde_json::from_str(&format!(r#"{{"@id":"urn:n","S231:unit":{value}}}"#))
        .expect("the node reads");
    assert_eq!(format!("{node:?}"), format!("{compact:?}"));
}

#[test]
fn an_alias_with_no_value_as_written_is_refused_and_never_read_from_its_held_text() {
    // Without the authored bytes there is no value as written, and the held text, which keeps
    // the last of a repeated member, is not read in its place.
    let text = format!(
        r#"{{"@id":"urn:n","{S231_CONTEXT_IRI}min":{{"@value":"1","@value":"2","@type":"t"}}}}"#
    );
    let mut node: Node = serde_json::from_str(&text).expect("the node reads");
    let before = (written(&node), format!("{node:?}"));
    let mut diags = DiagnosticList::new();
    let aliases = [Alias {
        key: format!("{S231_CONTEXT_IRI}min"),
        term: "min",
    }];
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
    assert_eq!(
        raised,
        ["node `urn:n` could not be re-read to normalize its property keys"]
    );
    assert_eq!((written(&node), format!("{node:?}")), before);
}

#[test]
fn every_key_the_rewrite_moves_has_its_value_written_down() {
    // `aliases_of` moves a key only when `expand_key` finds a modeled term for it, and the scan
    // writes down the value of every such key the parse holds as pass-through. Pinned over every
    // spelling: by IRI, through another prefix and a `@context` term, the second spellings.
    let table: PrefixTable = [
        ("S231", S231_CONTEXT_IRI),
        ("s", S231_CONTEXT_IRI),
        ("qudt", "http://qudt.org/schema/qudt#"),
        ("lowerBound", "http://data.ashrae.org/S231#min"),
        ("ex", "http://example.org#"),
    ]
    .into_iter()
    .map(|(term, iri)| (term.to_owned(), iri.to_owned()))
    .collect();
    let mut keys: Vec<String> = spellings().into_iter().map(|(key, _)| key).collect();
    keys.extend(MODELED_TERMS.iter().map(|term| format!("s:{term}")));
    keys.push("lowerBound".to_owned());
    let scope = KeyScope {
        table: &table,
        subject: "urn:n",
    };
    for key in &keys {
        let mut budget = ExpansionBudget::new();
        let mut diags = DiagnosticList::new();
        let moved = matches!(
            scope.meaning(key, &mut budget, &mut diags),
            KeyMeaning::Own(_)
        );
        assert!(moved, "{key}");
        assert!(names_modeled_property(key, &table), "{key}");
    }
    // A compact key is the parse's own, and a key that names nothing is skipped.
    for key in [
        "S231:min",
        "S231:unit",
        "@id",
        "@type",
        "ex:min",
        "min",
        "S231:minimum",
        "http://data.ashrae.org/S231#Min",
        "qudt:hasQuantityKind",
    ] {
        assert!(!names_modeled_property(key, &table), "{key}");
    }
}
