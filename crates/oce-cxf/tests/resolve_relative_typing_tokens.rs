//! A typing token whose expansion is no absolute IRI is refused as `relative-iri` (issue #636,
//! owner rulings of 2026-11-28 and 2026-12-01).
//!
//! Until then a typing token that did not expand was kept as written and never refused: a leaf
//! typed with the bare class path `CDL.Reals.Add` was looked up by the text after its last `#`
//! and loaded as that class, and a composite, never reading its `@type`, ran its children whatever
//! the type said (a Hangul filler or a fullwidth letter before `S231:` among them). The tracked
//! fixtures that typed blocks that way were re-stamped to absolute IRIs first, with their content
//! ids, import outcomes and receipts unchanged.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand. What
//! must still load is pinned beside it.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

const S231_NS: &str = "http://data.ashrae.org/S231#";
const ROOT: &str = "http://example.org#R";
const SUB: &str = "http://example.org#R.sub";
const CON: &str = "http://example.org#R.con";
const OUT: &str = "http://example.org#R.con.y";
const CONSTANT: &str = "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant";

/// A root typed `S231:Block` holding the nested composite `R.sub`, which holds one `Constant`,
/// under `context`.
fn document(context: Json) -> Json {
    json!({
        "@context": context,
        "@graph": [
            { "@id": ROOT, "@type": "S231:Block", "S231:containsBlock": { "@id": SUB } },
            { "@id": SUB, "@type": "S231:Block", "S231:containsBlock": { "@id": CON } },
            {
                "@id": CON,
                "@type": CONSTANT,
                "S231:hasParameter": { "@id": "http://example.org#R.con.k" },
                "S231:hasOutput": { "@id": OUT }
            },
            { "@id": "http://example.org#R.con.k", "S231:value": 1.0 },
            {
                "@id": OUT,
                "@type": "S231:RealOutput",
                "S231:isOfDataType": { "@id": "S231:Real" }
            }
        ]
    })
}

/// [`document`] under the usual context, with `ex` bound.
fn base() -> Json {
    document(json!({ "S231": S231_NS, "ex": "http://example.org#" }))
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
    import_cxf(&bytes, &ResolveOptions::default()).map(|(graph, report)| {
        assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
        graph.blocks.len()
    })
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

/// The `relative-iri` refusal of the typing token `token` in `slot` on `subject`'s node `owner`.
fn relative_on(owner: &str, subject: &str, slot: &str, token: &str) -> Diagnostic {
    let location = if owner.is_empty() {
        "on a node without @id".to_owned()
    } else {
        format!("on node `{owner}`")
    };
    let (shown, why) = if token.trim().len() != token.len() {
        (
            format!("{token:?}"),
            "carries surrounding whitespace, which no IRI holds, so it is",
        )
    } else if token.contains(char::is_whitespace) {
        (
            format!("{token:?}"),
            "holds whitespace, which no IRI holds, so it is",
        )
    } else {
        (format!("`{token}`"), "is")
    };
    Diagnostic::error(
        DiagCode::RelativeIri,
        format!(
            "{slot} {shown} {location} {why} a relative IRI reference, and the document \
             declares no @base to resolve it against; write the type as an absolute IRI, or as a \
             compact IRI under a prefix the @context binds"
        ),
    )
    .with_subject(subject)
}

/// [`relative_on`] about the node `owner` itself.
fn relative(owner: &str, slot: &str, token: &str) -> Diagnostic {
    relative_on(owner, owner, slot, token)
}

/// Typing tokens with no absolute form, each as the document writes it.
const RELATIVE: [&str; 12] = [
    // The bare class paths the re-stamped fixtures wrote.
    "CDL.Reals.Add",
    "Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
    "NotAnIri",
    // A prefix that is no RFC 3986 scheme and that nothing binds, with and without `//`.
    "2024:Block",
    "2024://Block",
    ":Block",
    // A scheme with nothing after it.
    "ab:",
    // Whitespace: inside a bound prefix's suffix, around the `:`, around the token.
    "ex:c d",
    "S2310 :Block",
    " http://example.org#Block",
    "http://example.org#Block\u{a0}",
    // A character before `S231:` that is no scheme letter: a fullwidth S. Invisible fillers fail earlier.
    "\u{FF33}231:ExtensionBlock",
];

#[test]
fn the_controls_load() {
    assert_eq!(loads(&base()), 1);
}

#[test]
fn a_relative_type_is_refused_on_a_root_a_composite_a_leaf_and_a_connector() {
    for token in RELATIVE {
        for id in [ROOT, SUB, CON, OUT] {
            let doc = with(base(), id, "@type", json!(token));
            assert_eq!(
                refusal(&doc),
                [relative(id, "@type", token)],
                "{token:?} on {id}"
            );
        }
    }
}

#[test]
fn a_relative_data_type_is_refused() {
    for token in RELATIVE
        .into_iter()
        .chain(["Real", "Buildings.Controls.OBC.CDL.Types.Smoothness"])
    {
        let doc = with(base(), OUT, "S231:isOfDataType", json!({ "@id": token }));
        assert_eq!(
            refusal(&doc),
            [relative(OUT, "S231:isOfDataType", token)],
            "{token:?}"
        );
    }
}

#[test]
fn the_absolute_spellings_of_the_same_classes_load() {
    // The spelling the re-stamped fixtures use, the bare class path under the example namespace,
    // and a compact IRI through a bound prefix: the leaf's class is read from its fragment.
    for token in [
        CONSTANT,
        "http://example.org#CDL.Reals.Sources.Constant",
        "ex:Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
        "urn:vendor:lib#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
    ] {
        assert_eq!(
            loads(&with(base(), CON, "@type", json!(token))),
            1,
            "{token}"
        );
    }
    // A composite's own class in another namespace is read nowhere, as before.
    for token in [
        "http://example.org#Vendor.Sequences.Outer",
        "ex:Vendor.Outer",
        "urn:x",
    ] {
        assert_eq!(
            loads(&with(base(), SUB, "@type", json!(token))),
            1,
            "{token}"
        );
    }
    // An absolute class token that names nothing keeps its no-match refusal.
    let diags = refusal(&with(base(), CON, "@type", json!("urn:NotAClass")));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::ClassNotFound);
}

#[test]
fn a_whole_token_term_is_read_through_its_binding_whatever_its_spelling() {
    // A `@context` term of exactly that spelling expands it, whitespace and all.
    let mut context = json!({ "S231": S231_NS });
    context["my class"] = json!(CONSTANT);
    context[" padded "] = json!(CONSTANT);
    context["Constant"] = json!(CONSTANT);
    for token in ["my class", " padded ", "Constant"] {
        let doc = with(document(context.clone()), CON, "@type", json!(token));
        assert_eq!(loads(&doc), 1, "{token:?}");
    }
}

#[test]
fn a_more_specific_refusal_of_the_same_token_wins_and_is_the_only_one() {
    let context = json!({ "S231": S231_NS, "s231": S231_NS });
    let vocabulary = "which is no term of the S231 vocabulary the engine reads (a CXF-Core class \
                      or data type, a term the engine writes, a registered CDL block class, or a \
                      CDL or G36 enumeration type by its full path)";
    for (token, code, message) in [
        (
            "\u{3164}S231:ExtensionBlock",
            DiagCode::MalformedDocument,
            format!(
                "@type `\\u{{3164}}S231:ExtensionBlock` on node `{SUB}` carries U+3164, a \
                 default-ignorable character, which no reader can see; write the type without invisible characters"
            ),
        ),
        // A format or control character.
        (
            "\u{200B}Block",
            DiagCode::MalformedDocument,
            format!(
                "@type `\\u{{200B}}Block` on node `{SUB}` carries U+200B, a format character \
                 (Cf), which no reader can see; write the type without invisible characters"
            ),
        ),
        // An S231 term once its surrounding whitespace is trimmed.
        (
            " S231:Block",
            DiagCode::MalformedDocument,
            format!(
                "@type \" S231:Block\" on node `{SUB}` carries surrounding whitespace; without it, \
                 it names `Block` in `{S231_NS}`; write it as `S231:Block`"
            ),
        ),
        // The S231 prefix in another letter case, its suffix holding whitespace.
        (
            "s231:Ext Block",
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "@type `s231:Ext Block` on node `{SUB}` begins `s231:`, which is `S231:` in another \
                 letter case, and is read as no S231 term; the S231 vocabulary is read only in \
                 `{S231_NS}`; write the S231 term with no whitespace"
            ),
        ),
        // A near miss of the S231 namespace whose term holds whitespace.
        (
            "HTTP://data.ashrae.org/S231#Ext Block",
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "@type `HTTP://data.ashrae.org/S231#Ext Block` on node `{SUB}` is in \
                 `HTTP://data.ashrae.org/S231#`; the S231 vocabulary is read only in `{S231_NS}`; \
                 write the S231 term with no whitespace"
            ),
        ),
        // A literal `S231:` before a term the vocabulary does not hold, and before none (which
        // expands to the namespace alone).
        (
            "S231:Ext Block",
            DiagCode::MalformedDocument,
            format!("@type `S231:Ext Block` on node `{SUB}` names `Ext Block`, {vocabulary}"),
        ),
        (
            "S231:",
            DiagCode::MalformedDocument,
            format!("@type `{S231_NS}` on node `{SUB}` names ``, {vocabulary}"),
        ),
    ] {
        assert_eq!(
            refusal(&with(document(context.clone()), SUB, "@type", json!(token))),
            [Diagnostic::error(code, message).with_subject(SUB)],
            "{token:?}"
        );
    }
}

#[test]
fn each_relative_token_of_a_type_list_is_one_refusal() {
    let doc = with(
        base(),
        CON,
        "@type",
        json!([CONSTANT, "CDL.Reals.Abs", "S231:Block", "NotAnIri"]),
    );
    let mut expected = vec![
        relative(CON, "@type", "CDL.Reals.Abs"),
        relative(CON, "@type", "NotAnIri"),
    ];
    expected.sort_by(|a, b| a.message.cmp(&b.message));
    let mut diags = refusal(&doc);
    diags.sort_by(|a, b| a.message.cmp(&b.message));
    assert_eq!(diags, expected);
}

#[test]
fn idless_vocabulary_refusals_name_the_location_and_use_the_token_as_subject() {
    for (token, subject) in [
        ("S231:Blok", "http://data.ashrae.org/S231#Blok"),
        (
            "https://data.ashrae.org/S231#Block",
            "https://data.ashrae.org/S231#Block",
        ),
        ("s231:Block", "s231:Block"),
        (" S231:Block", " S231:Block"),
        (" s231:Block", " s231:Block"),
        ("S231:B\u{200B}lock", "S231:B\\u{200B}lock"),
    ] {
        let mut doc = base();
        doc["@graph"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@type":token}));
        let errors = refusal(&doc);
        assert_eq!(errors.len(), 1, "{token}");
        assert_eq!(errors[0].subject.as_deref(), Some(subject), "{token}");
        assert!(
            errors[0].message.contains("on a node without @id"),
            "{errors:?}"
        );
    }
}

#[test]
fn a_node_with_no_id_is_named_by_its_token() {
    // The subject is the node's `@id`, or the token itself where the node has none.
    let mut doc = base();
    doc["@graph"]
        .as_array_mut()
        .expect("@graph")
        .push(json!({ "@id": "", "@type": "CDL.Reals.Add" }));
    assert_eq!(
        refusal(&doc),
        [relative_on("", "CDL.Reals.Add", "@type", "CDL.Reals.Add")]
    );
}

#[test]
fn a_long_relative_token_is_quoted_at_the_identifier_limit() {
    let token = format!("CDL.{}", "A".repeat(1 << 20));
    let diags = refusal(&with(base(), CON, "@type", json!(token)));
    let quoted = format!("{}…", &token[..509]);
    assert_eq!(diags, [relative(CON, "@type", &quoted)]);
}
