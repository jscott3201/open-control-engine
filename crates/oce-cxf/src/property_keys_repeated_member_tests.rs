//! A key written by its IRI is read as its compact spelling is (issue #890), and a member written
//! twice is refused under either (issues #898 and #899): for every modeled term and every place a
//! repeat can sit, the node's reader refuses both spellings, and for a well-formed value the
//! rewrite gives the node the compact spelling's node, or refuses it where the compact spelling's
//! parse does.

use std::collections::BTreeMap;

use super::tests::authored;
use super::*;
use crate::TermAttr;

/// A value's description, its text, and the key it first writes twice in key order with its
/// count (`None` for a well-formed value).
type ValueCase = (&'static str, &'static str, Option<(&'static str, usize)>);

/// Values of every shape a modeled field reads, each with a member written twice somewhere in
/// it, and the well-formed controls beside them.
const VALUES: [ValueCase; 19] = [
    (
        "a typed literal's @value",
        r#"{"@value":"1","@value":"2","@type":"t"}"#,
        Some(("@value", 2)),
    ),
    (
        "a typed literal's @type",
        r#"{"@value":"1","@type":"t","@type":"u"}"#,
        Some(("@type", 2)),
    ),
    ("an @id", r#"{"@id":"a","@id":"b"}"#, Some(("@id", 2))),
    (
        "an @id beside a key",
        r#"{"@id":"a","@id":"b","k":1}"#,
        Some(("@id", 2)),
    ),
    (
        "a typed literal's @value beside an @id",
        r#"{"@value":"K","@value":"K","@type":"t","@id":"x"}"#,
        Some(("@value", 2)),
    ),
    (
        "a list element's @id",
        r#"[{"@id":"a"},{"@id":"a","@id":"b"}]"#,
        Some(("@id", 2)),
    ),
    (
        "a list element's @value",
        r#"[{"@value":"1","@type":"t"},{"@value":"1","@value":"2","@type":"t"}]"#,
        Some(("@value", 2)),
    ),
    (
        "a nested list's typed literal",
        r#"[[{"@value":"1","@value":"2","@type":"t"}]]"#,
        Some(("@value", 2)),
    ),
    (
        "a reference's other key",
        r#"{"@id":"a","k":1,"k":2}"#,
        Some(("k", 2)),
    ),
    (
        "inside a reference's other key",
        r#"{"@id":"a","k":{"x":1,"x":2}}"#,
        Some(("x", 2)),
    ),
    (
        "a typed literal's other key",
        r#"{"@value":"1","@type":"t","k":1,"k":2}"#,
        Some(("k", 2)),
    ),
    (
        "inside a typed literal's other key",
        r#"{"@value":"1","@type":"t","k":{"x":1,"x":2}}"#,
        Some(("x", 2)),
    ),
    ("an object of no shape", r#"{"a":1,"a":2}"#, Some(("a", 2))),
    ("inside a list", r#"[{"a":1,"a":2}]"#, Some(("a", 2))),
    // Well-formed: read as the compact spelling reads them.
    ("a typed literal", r#"{"@value":"1","@type":"t"}"#, None),
    ("a reference", r#"{"@id":"a"}"#, None),
    ("a string", r#""K""#, None),
    ("a number", "1.50", None),
    ("a list", r#"[{"@id":"a"},{"@id":"b","k":[{}]}]"#, None),
];

/// The node reader's refusal of `key` written `count` times, with no recorder installed.
fn written_twice(key: &str, count: usize) -> String {
    format!(
        "an object writes the key `{key}` {count} times; an object may write a key once, and a \
         repeat would silently keep only one of the values"
    )
}

/// A parse error's message less its position.
fn unplaced(error: &serde_json::Error) -> String {
    let message = error.to_string();
    let position = format!(" at line {} column {}", error.line(), error.column());
    message
        .strip_suffix(&position)
        .expect("a position")
        .to_owned()
}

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
fn every_term_with_a_member_written_twice_is_refused_under_its_iri_and_its_compact_key() {
    // Before issues #898 and #899 the node read and the rewrite refused or kept what the compact
    // spelling did; now the reader refuses the node under either spelling. By its IRI the key is
    // pass-through, and the refusal is the repeat's. By its compact key the field's own reader
    // gives it: the repeat's, or a refusal of the value's shape it gave before.
    let mut refusals: BTreeMap<String, usize> = BTreeMap::new();
    let mut cases = 0;
    for (key, term) in spellings() {
        for (place, value, repeat) in VALUES {
            let Some((repeated, count)) = repeat else {
                continue;
            };
            let iri =
                serde_json::from_str::<Node>(&format!(r#"{{"@id":"urn:n","{key}":{value}}}"#))
                    .expect_err("refused by its IRI");
            assert_eq!(
                unplaced(&iri),
                written_twice(repeated, count),
                "{key}, {place}"
            );
            let compact = serde_json::from_str::<Node>(&format!(
                r#"{{"@id":"urn:n","S231:{term}":{value}}}"#
            ))
            .expect_err("refused by its compact key");
            *refusals.entry(unplaced(&compact)).or_default() += 1;
            cases += 1;
        }
    }
    // 29 spellings × 14 values.
    assert_eq!(cases, 406);
    assert_eq!(refusals, compact_refusals());
}

/// What the compact spelling of each modeled term is refused with across [`VALUES`]' repeats,
/// with how many times: the repeat's refusal where the field's reader reaches the repeat, and
/// the refusal of the value's shape where it is refused first. By field: a term (seven
/// spellings) reaches every repeat; a reference (eight terms) is refused for a missing or a
/// second `@id` first, and reaches a repeat beside its `@id` or inside a value; a typed literal
/// (four terms) matches no arm but for a repeat beside its `@value` or inside a value; a string,
/// a boolean or a number (ten terms, the label's list included) reads no object or list.
fn compact_refusals() -> BTreeMap<String, usize> {
    let repeats = [
        ("@id", 21),
        ("@type", 7),
        ("@value", 36),
        ("a", 14),
        ("k", 26),
        ("x", 38),
    ];
    let shapes = [
        (
            "data did not match any variant of untagged enum CxfValue",
            44,
        ),
        ("duplicate field `@id`", 23),
        ("invalid type: map, expected a boolean", 40),
        ("invalid type: map, expected a string", 53),
        ("invalid type: map, expected i64", 10),
        ("invalid type: sequence, expected a boolean", 16),
        ("invalid type: sequence, expected a string", 17),
        ("invalid type: sequence, expected i64", 4),
        ("invalid type: sequence, expected struct IriRef", 11),
        ("missing field `@id`", 46),
    ];
    repeats
        .into_iter()
        .map(|(key, count)| (written_twice(key, 2), count))
        .chain(
            shapes
                .into_iter()
                .map(|(message, count)| (message.to_owned(), count)),
        )
        .collect()
}

#[test]
fn every_term_written_by_its_iri_reads_a_well_formed_value_as_its_compact_spelling_does() {
    let (mut refused, mut read, mut other) = (0, 0, 0);
    for (key, term) in spellings() {
        for (place, value, repeat) in VALUES {
            if repeat.is_some() {
                continue;
            }
            let compact = serde_json::from_str::<Node>(&format!(
                r#"{{"@id":"urn:n","S231:{term}":{value}}}"#
            ));
            let text = format!(r#"{{"@id":"urn:n","{key}":{value}}}"#);
            let mut node: Node = serde_json::from_str(&text).expect("the node reads");
            let before = (written(&node), format!("{node:?}"));
            let graph = authored(&text);
            let mut diags = AuthoredDiagnostics::new();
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
            let (listed, _) = diags.into_list().0.into_parts();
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
                    let message = unplaced(&error);
                    let message = message.as_str();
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
    // 29 spellings × 5 values: 67 read, 78 refused, and 14 of the read held as a term of no
    // shape (seven spellings of a term, a number and a list each), which the resolver refuses.
    assert_eq!((read, refused, other), (67, 78, 14));
}

#[test]
fn the_issues_unit_is_refused_by_its_iri_as_by_its_compact_key() {
    // Issue #890's unit, which the held text read as `degC` alone: no node reads now, under
    // either key, and the two refusals are one message.
    let value =
        r#"{"@value":"K","@value":"degC","@type":"http://www.w3.org/2001/XMLSchema#string"}"#;
    for key in [format!("{S231_CONTEXT_IRI}unit"), "S231:unit".to_owned()] {
        let text = format!(r#"{{"@id":"urn:n","{key}":{value}}}"#);
        let error = serde_json::from_str::<Node>(&text).expect_err("refused");
        assert_eq!(unplaced(&error), written_twice("@value", 2), "{key}");
    }
}

#[test]
fn an_alias_with_no_value_as_written_is_refused_and_never_read_from_its_held_text() {
    // Without the authored bytes there is no value as written, and the held text, which is the
    // value as the parse canonicalized it, is not read in its place.
    let text = format!(
        r#"{{"@id":"urn:n","{S231_CONTEXT_IRI}min":{{"@value":"1","@type":"t","k":[1,0]}}}}"#
    );
    let mut node: Node = serde_json::from_str(&text).expect("the node reads");
    let before = (written(&node), format!("{node:?}"));
    let mut diags = AuthoredDiagnostics::new();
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
    let (listed, _) = diags.into_list().0.into_parts();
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
        locals: &LocalNames::new(&table),
        table: &table,
        subject: "urn:n",
    };
    for key in &keys {
        let mut budget = ExpansionBudget::new();
        let mut diags = AuthoredDiagnostics::new();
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
