//! A typing token that names an S231 term only once its surrounding whitespace is trimmed is
//! refused as `malformed-document`, subject the node that carries it (GitHub issue #587). No
//! whitespace-bearing token expands, so before this rule it was kept as written and read as no S231
//! type at all: a composite never reads its `@type`, so a root typed `"S231:ExtensionBlock "` with
//! a child loaded and ran the child, and a connector typed `"S231:RealOutput "` loaded on its
//! `isOfDataType`.
//!
//! Every refusal is pinned as the complete diagnostic list, stated by hand.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

const S231_NS: &str = "http://data.ashrae.org/S231#";
const ROOT: &str = "http://example.org#R";
const CON: &str = "http://example.org#R.con";
const CONSTANT: &str = "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant";

/// A root typed `S231:Block` with one `Constant` child, under `context`.
fn document(context: Json) -> Json {
    json!({
        "@context": context,
        "@graph": [
            { "@id": ROOT, "@type": "S231:Block", "S231:containsBlock": { "@id": CON } },
            {
                "@id": CON,
                "@type": CONSTANT,
                "S231:hasParameter": { "@id": "http://example.org#R.con.k" },
                "S231:hasOutput": { "@id": "http://example.org#R.con.y" }
            },
            { "@id": "http://example.org#R.con.k", "S231:value": 1.0 },
            {
                "@id": "http://example.org#R.con.y",
                "@type": "S231:RealOutput",
                "S231:isOfDataType": { "@id": "S231:Real" }
            }
        ]
    })
}

/// [`document`] under the usual context.
fn base() -> Json {
    document(json!({ "S231": S231_NS }))
}

/// A root with a nested composite `R.sub`, which holds the `Constant`.
fn nested() -> Json {
    let mut doc = base();
    let graph = doc["@graph"].as_array_mut().expect("@graph");
    graph[0]["S231:containsBlock"] = json!({ "@id": "http://example.org#R.sub" });
    graph.push(json!({
        "@id": "http://example.org#R.sub",
        "@type": "S231:Block",
        "S231:containsBlock": { "@id": CON }
    }));
    doc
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
        Err(CxfError::Validation(diags)) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The refusal of `token` in `slot` on `owner`, which names `term` in `namespace`.
fn near_miss(owner: &str, slot: &str, token: &str, term: &str, namespace: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "{slot} {token:?} on node `{owner}` carries surrounding whitespace; without it, it \
             names `{term}` in `{namespace}`; write it as `S231:{term}`"
        ),
    )
    .with_subject(owner)
}

#[test]
fn the_controls_load() {
    assert_eq!(loads(&base()), 1);
    assert_eq!(loads(&nested()), 1);
}

#[test]
fn a_root_typed_a_near_miss_of_extensionblock_is_refused() {
    // The issue's reproduction. Before: the root loaded and ran its child.
    let doc = with(base(), ROOT, "@type", json!("S231:ExtensionBlock "));
    assert_eq!(
        refusal(&doc),
        vec![
            Diagnostic::error(
                DiagCode::MalformedDocument,
                "@type \"S231:ExtensionBlock \" on node `http://example.org#R` carries \
                 surrounding whitespace; without it, it names `ExtensionBlock` in \
                 `http://data.ashrae.org/S231#`; write it as `S231:ExtensionBlock`",
            )
            .with_subject(ROOT)
        ]
    );
}

#[test]
fn every_whitespace_and_spelling_of_an_s231_type_is_refused_on_the_root() {
    let full = format!("{S231_NS}ExtensionBlock");
    for token in [
        " S231:ExtensionBlock".to_owned(),
        "S231:ExtensionBlock\t".to_owned(),
        "\nS231:Block\n".to_owned(),
        "S231:Block\u{a0}".to_owned(),
        format!("{full} "),
        format!(" {full}"),
    ] {
        let term = if token.contains("ExtensionBlock") {
            "ExtensionBlock"
        } else {
            "Block"
        };
        let doc = with(base(), ROOT, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            vec![near_miss(ROOT, "@type", &token, term, S231_NS)],
            "{token:?}"
        );
    }
    // One near miss in a list of types is enough.
    let doc = with(
        base(),
        ROOT,
        "@type",
        json!(["S231:Block", "S231:ExtensionBlock "]),
    );
    assert_eq!(
        refusal(&doc),
        vec![near_miss(
            ROOT,
            "@type",
            "S231:ExtensionBlock ",
            "ExtensionBlock",
            S231_NS
        )]
    );
}

#[test]
fn a_near_miss_is_refused_on_a_nested_composite_a_leaf_a_connector_and_a_parameter() {
    // Before, each loaded except the leaf, which no class matched (`class-not-found`).
    let cases = [
        (
            nested(),
            "http://example.org#R.sub",
            "@type",
            "S231:ExtensionBlock ",
            "ExtensionBlock",
        ),
        (
            base(),
            CON,
            "@type",
            " S231:ExtensionBlock",
            "ExtensionBlock",
        ),
        (
            base(),
            "http://example.org#R.con.y",
            "@type",
            "S231:RealOutput ",
            "RealOutput",
        ),
        (
            base(),
            "http://example.org#R.con.k",
            "@type",
            "S231:Parameter ",
            "Parameter",
        ),
    ];
    for (doc, owner, slot, token, term) in cases {
        let doc = with(doc, owner, slot, json!(token));
        assert_eq!(
            refusal(&doc),
            vec![near_miss(owner, slot, token, term, S231_NS)],
            "{owner}"
        );
    }
}

#[test]
fn a_near_miss_data_type_is_refused_by_the_same_rule() {
    // Before: `unresolved-reference`, "unresolved isOfDataType", subject the token.
    let owner = "http://example.org#R.con.y";
    let doc = with(
        base(),
        owner,
        "S231:isOfDataType",
        json!({ "@id": "S231:Real " }),
    );
    assert_eq!(
        refusal(&doc),
        vec![near_miss(
            owner,
            "S231:isOfDataType",
            "S231:Real ",
            "Real",
            S231_NS
        )]
    );
}

#[test]
fn a_near_miss_in_a_foreign_namespace_is_refused_as_a_near_miss() {
    // Before, all three loaded: the retired namespace is refused only as a prefix of the token as
    // written, the `https:` extension block only as an exact spelling, and no other `https:` type
    // at all.
    for (token, namespace) in [
        (
            " http://data.ashrae.org/S231P#ExtensionBlock",
            "http://data.ashrae.org/S231P#",
        ),
        (
            "https://data.ashrae.org/S231#ExtensionBlock ",
            "https://data.ashrae.org/S231#",
        ),
        (
            "https://data.ashrae.org/S231P#Block\t",
            "https://data.ashrae.org/S231P#",
        ),
    ] {
        let term = if token.contains("ExtensionBlock") {
            "ExtensionBlock"
        } else {
            "Block"
        };
        let doc = with(base(), ROOT, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            vec![near_miss(ROOT, "@type", token, term, namespace)],
            "{token:?}"
        );
    }
    // The retired namespace with only trailing whitespace is a near miss too, reported once.
    // Before: `vocabulary-namespace-mismatch`, since the token as written starts with it.
    let token = "http://data.ashrae.org/S231P#Block ";
    let doc = with(base(), ROOT, "@type", json!(token));
    assert_eq!(
        refusal(&doc),
        vec![near_miss(
            ROOT,
            "@type",
            token,
            "Block",
            "http://data.ashrae.org/S231P#"
        )]
    );
}

#[test]
fn a_near_miss_is_read_through_the_document_s_own_bindings() {
    // A document that binds no `S231` prefix reads compact `S231:` terms in the S231 namespace;
    // another prefix bound to it, and a term bound to an S231 class, read there too.
    let unbound = with(
        document(json!({})),
        ROOT,
        "@type",
        json!("S231:ExtensionBlock "),
    );
    assert_eq!(
        refusal(&unbound),
        vec![near_miss(
            ROOT,
            "@type",
            "S231:ExtensionBlock ",
            "ExtensionBlock",
            S231_NS
        )]
    );
    let context =
        json!({ "S231": S231_NS, "s231": S231_NS, "Ext": format!("{S231_NS}ExtensionBlock") });
    for token in ["s231:ExtensionBlock ", " Ext"] {
        let doc = with(document(context.clone()), ROOT, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            vec![near_miss(ROOT, "@type", token, "ExtensionBlock", S231_NS)],
            "{token:?}"
        );
    }
}

#[test]
fn tokens_that_name_no_s231_term_once_trimmed_are_left_to_the_later_checks() {
    // Inner whitespace alone is not a near miss, and neither is a token that names nothing in the
    // S231 namespace once trimmed. Of these, a token in the S231 namespace is refused by the
    // vocabulary check that follows (GitHub #620); any other is no absolute IRI as written, and is
    // refused as relative (issue #636). Until then those loaded: a root reads no type.
    // The message quotes the token after expansion: `S231:` expands to the bare namespace.
    for (token, quoted, term) in [
        (
            "S231: ExtensionBlock",
            "S231: ExtensionBlock",
            " ExtensionBlock",
        ),
        ("S231:", "http://data.ashrae.org/S231#", ""),
    ] {
        let doc = with(base(), ROOT, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            vec![
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!(
                        "@type `{quoted}` on node `{ROOT}` names `{term}`, which is no term of the \
                         S231 vocabulary the engine reads (a CXF-Core class or data type, a term \
                         the engine writes, a registered CDL block class, or a CDL or G36 \
                         enumeration type by its full path)"
                    ),
                )
                .with_subject(ROOT)
            ],
            "{token:?}"
        );
    }
    // A leaf class with stray whitespace matched no class (`class-not-found`); it is relative now
    // too.
    let leaf = format!("{CONSTANT} ");
    for (id, token) in [
        (ROOT, " S231: "),
        (ROOT, " "),
        (ROOT, "http://example.org#Block "),
        (CON, leaf.as_str()),
    ] {
        let doc = with(base(), id, "@type", json!(token));
        // A token longer than 64 bytes is quoted as an excerpt.
        let shown = if token.len() > 512 {
            format!("{}…", &token[..509])
        } else {
            token.to_owned()
        };
        assert_eq!(
            refusal(&doc),
            vec![
                Diagnostic::error(
                    DiagCode::RelativeIri,
                    format!(
                        "@type {shown:?} on node `{id}` carries surrounding whitespace, which no \
                         IRI holds, so it is a relative IRI reference, and the document declares \
                         no @base to resolve it against; write the type as an absolute IRI, or as \
                         a compact IRI under a prefix the @context binds"
                    ),
                )
                .with_subject(id)
            ],
            "{token:?}"
        );
    }
}

#[test]
fn a_near_miss_with_whitespace_inside_too_is_refused_without_a_suggestion() {
    // Surrounding whitespace and whitespace inside: refused, as #619 refused it, but no spelling
    // without the surrounding whitespace names a term, so the message offers none (#619's offered
    // `S231: ExtensionBlock`, still broken). Before this fix round the PR left these to the
    // readers, and the root loaded and ran its child.
    for (token, namespace) in [
        (" S231: ExtensionBlock", S231_NS),
        ("S231:Extension Block\t", S231_NS),
        (
            " https://data.ashrae.org/S231#Extension Block",
            "https://data.ashrae.org/S231#",
        ),
    ] {
        let doc = with(base(), ROOT, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            vec![
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!(
                        "@type {token:?} on node `{ROOT}` carries surrounding whitespace, and \
                         whitespace inside it too, so it names no term in `{namespace}` as \
                         written; write the S231 term with no whitespace"
                    ),
                )
                .with_subject(ROOT)
            ],
            "{token:?}"
        );
    }
}

#[test]
fn a_long_token_and_its_term_are_quoted_as_excerpts() {
    // A message quotes at most 64 bytes of the token and of the term, cut on a character boundary
    // and marked `…` (GitHub #602), however long the document writes them.
    // The `é` straddles byte 64 of the term, so it is left out whole.
    let term = format!("{}é{}", "B".repeat(63), "k".repeat(1 << 20));
    let token = format!("S231:{term} ");
    let doc = with(base(), ROOT, "@type", json!(token));
    let quoted = format!("{}…", &token[..509]);
    let named = format!("{}…", &term[..509]);
    assert_eq!(
        refusal(&doc),
        vec![
            Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "@type {quoted:?} on node `{ROOT}` carries surrounding whitespace; without it, \
                     it names `{named}` in `{S231_NS}`; write it as `S231:{named}`"
                ),
            )
            .with_subject(ROOT)
        ]
    );
}

#[test]
fn every_near_miss_in_a_document_is_reported_in_a_stable_order() {
    let mut doc = with(base(), ROOT, "@type", json!("S231:ExtensionBlock "));
    doc = with(
        doc,
        "http://example.org#R.con.k",
        "@type",
        json!(" S231:Parameter"),
    );
    doc = with(
        doc,
        "http://example.org#R.con.y",
        "@type",
        json!("S231:RealOutput "),
    );
    doc = with(
        doc,
        "http://example.org#R.con.y",
        "S231:isOfDataType",
        json!({ "@id": "S231:Real\t" }),
    );
    let expected = vec![
        near_miss(
            ROOT,
            "@type",
            "S231:ExtensionBlock ",
            "ExtensionBlock",
            S231_NS,
        ),
        near_miss(
            "http://example.org#R.con.k",
            "@type",
            " S231:Parameter",
            "Parameter",
            S231_NS,
        ),
        near_miss(
            "http://example.org#R.con.y",
            "@type",
            "S231:RealOutput ",
            "RealOutput",
            S231_NS,
        ),
        near_miss(
            "http://example.org#R.con.y",
            "S231:isOfDataType",
            "S231:Real\t",
            "Real",
            S231_NS,
        ),
    ];
    let first = refusal(&doc);
    assert_eq!(first, expected);
    for _ in 0..8 {
        assert_eq!(refusal(&doc), first);
    }
}
