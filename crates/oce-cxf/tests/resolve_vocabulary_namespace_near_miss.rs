//! A typing token that only resembles the S231 vocabulary is refused as
//! `vocabulary-namespace-mismatch`, whatever its term (issue #636; owner ruling of 2026-11-28).
//!
//! A `@type` or `isOfDataType` token is read in the S231 namespace only as written; anywhere else
//! it is read by its trailing term, and a composite never reads its `@type` at all. So a nested
//! composite typed `HTTP://data.ashrae.org/S231#ExtensionBlock`, or `s231:ExtensionBlock` under no
//! `s231` binding, loaded and ran its child as a composite, and a connector typed
//! `http://data.ashrae.org/s231#RealOutput` loaded, read by its trailing term. Two spellings are
//! refused now: a near miss of the S231 namespace, its path in any ASCII letter case, and the
//! `S231` prefix in another letter case where the `@context` does not bind it.
//!
//! Every refusal is pinned as the complete diagnostic list, stated by hand. What must still load
//! is pinned beside it: the ruling sets no rule for the shape of a composite's own class.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

const S231_NS: &str = "http://data.ashrae.org/S231#";
const ROOT: &str = "http://example.org#R";
const SUB: &str = "http://example.org#R.sub";
const CON: &str = "http://example.org#R.con";
const OUT: &str = "http://example.org#R.con.y";
const CONSTANT: &str = "Buildings.Controls.OBC.CDL.Reals.Sources.Constant";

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
                "@type": format!("http://example.org#{CONSTANT}"),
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

/// [`document`] under the usual context.
fn base() -> Json {
    document(json!({ "S231": S231_NS }))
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

/// The blocks `doc` loads: the `Constant`, wherever it is reached.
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

/// The refusal of `token` in `slot` on `owner`, which names `term` in `written`, a near miss of
/// the S231 namespace as the token writes it.
fn near_miss(owner: &str, slot: &str, token: &str, written: &str, term: &str) -> Diagnostic {
    let message = if term.is_empty() {
        // The namespace alone names no term, so no spelling of one is offered (the delta review
        // of GitHub #839).
        format!(
            "{slot} `{token}` on node `{owner}` is `{written}` with no term after it; the S231 \
             vocabulary is read only in `{S231_NS}`; write the type as `S231:` followed by the \
             term it means"
        )
    } else if slot == "@type" && term == "ExtensionBlock" {
        format!(
            "{slot} `{token}` on node `{owner}` names the class `ExtensionBlock` in `{written}`; \
             the S231 vocabulary is read only in `{S231_NS}`; write it as `S231:ExtensionBlock`"
        )
    } else {
        format!(
            "{slot} `{token}` on node `{owner}` is in `{written}`; the S231 vocabulary is read \
             only in `{S231_NS}`; write it as `S231:{term}`"
        )
    };
    Diagnostic::error(DiagCode::VocabularyNamespaceMismatch, message).with_subject(owner)
}

/// The refusal of `token` in `slot` on `owner`, which begins `prefix:`, `S231:` in another case.
/// The message holds whether or not the `@context` binds the prefix.
fn prefix_case(owner: &str, slot: &str, token: &str, prefix: &str, term: &str) -> Diagnostic {
    if term.is_empty() {
        return Diagnostic::error(
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "{slot} `{token}` on node `{owner}` is `{prefix}:`, which is `S231:` in another \
                 letter case, with no term after it; the S231 vocabulary is read only in \
                 `{S231_NS}`; write the type as `S231:` followed by the term it means"
            ),
        )
        .with_subject(owner);
    }
    let advice = if term.contains(' ') {
        "write the S231 term with no whitespace".to_owned()
    } else {
        format!("write it as `S231:{term}`")
    };
    Diagnostic::error(
        DiagCode::VocabularyNamespaceMismatch,
        format!(
            "{slot} `{token}` on node `{owner}` begins `{prefix}:`, which is `S231:` in another \
             letter case, and is read as no S231 term; the S231 vocabulary is read only in \
             `{S231_NS}`; {advice}"
        ),
    )
    .with_subject(owner)
}

/// The refusal of `token`, a look-alike only once its surrounding whitespace is trimmed, naming
/// `term` at `place` (`in \`<namespace as written>\``, or after the prefix): one
/// `malformed-document`, the spelling built from the trimmed token.
fn padded_look_alike(owner: &str, token: &str, term: &str, place: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "@type {token:?} on node `{owner}` carries surrounding whitespace; without it, it \
             names `{term}` {place}; write it as `S231:{term}`"
        ),
    )
    .with_subject(owner)
}

/// Where a token written after `prefix`, `S231` in another case, names its term.
fn after(prefix: &str) -> String {
    format!("after `{prefix}:`, which is `S231:` in another letter case")
}

/// `token` with surrounding whitespace before, after, and on both sides.
fn padded(token: &str) -> [String; 3] {
    [
        format!(" {token}"),
        format!("{token} "),
        format!(" {token}\t"),
    ]
}

/// Every near-miss spelling of the S231 namespace: each edit alone, then several together.
const NEAR_MISSES: [&str; 19] = [
    "HTTP://data.ashrae.org/S231#",
    "Http://data.ashrae.org/S231#",
    "http://DATA.ASHRAE.ORG/S231#",
    "http://data.ashrae.org/s231#",
    "http://data.ashrae.org:80/S231#",
    "http://data.ashrae.org:/S231#",
    "https://data.ashrae.org/S231#",
    "https://data.ashrae.org:443/S231#",
    "http://data.ashrae.org/S231/",
    "http://data.ashrae.org/S231##",
    "http://data.ashrae.org/S231#/",
    "http://data.ashrae.org/S231",
    "https://data.ashrae.org/s231#",
    "HTTP://DATA.ashrae.org:80/s231/",
    "HTTPS://data.ashrae.org:/S231/#",
    "http://DATA.ashrae.org/s231",
    // An empty path segment, alone and with other edits (owner ruling of 2026-12-01).
    "http://data.ashrae.org//S231#",
    "http://data.ashrae.org///s231#",
    "HTTPS://data.ashrae.org:443//S231/",
];

#[test]
fn the_controls_load() {
    assert_eq!(loads(&base()), 1);
    assert_eq!(loads(&document(json!({}))), 1);
}

#[test]
fn a_nested_composite_typed_in_a_near_miss_of_the_s231_namespace_is_refused() {
    // The issue's reproduction: before, each loaded and ran the child as a composite's.
    for written in NEAR_MISSES {
        for term in ["ExtensionBlock", "Block", "Blok", ""] {
            let token = format!("{written}{term}");
            let doc = with(base(), SUB, "@type", json!(token));
            assert_eq!(
                refusal(&doc),
                [near_miss(SUB, "@type", &token, written, term)],
                "{token}"
            );
        }
    }
}

#[test]
fn the_root_a_leaf_a_connector_and_a_data_type_are_held_to_it_too() {
    // A leaf's class in a near miss was read by its trailing term and loaded as that class. Its
    // token exceeds the free-text limit but fits the identifier limit.
    let leaf = format!("http://data.ashrae.org/s231#{CONSTANT}");
    let leaf_quoted = &leaf;
    let connector = "HTTP://data.ashrae.org/S231#RealOutput";
    let data_type = "http://data.ashrae.org:80/S231#Real";
    let root = "http://data.ashrae.org/S231/ExtensionBlock";
    for (id, slot, token, quoted, written, term) in [
        (
            ROOT,
            "@type",
            root,
            root,
            "http://data.ashrae.org/S231/",
            "ExtensionBlock",
        ),
        (
            CON,
            "@type",
            leaf.as_str(),
            leaf_quoted.as_str(),
            "http://data.ashrae.org/s231#",
            CONSTANT,
        ),
        (
            OUT,
            "@type",
            connector,
            connector,
            "HTTP://data.ashrae.org/S231#",
            "RealOutput",
        ),
        (
            OUT,
            "S231:isOfDataType",
            data_type,
            data_type,
            "http://data.ashrae.org:80/S231#",
            "Real",
        ),
    ] {
        let value = if slot == "@type" {
            json!(token)
        } else {
            json!({ "@id": token })
        };
        let doc = with(base(), id, slot, value);
        assert_eq!(
            refusal(&doc),
            [near_miss(id, slot, quoted, written, term)],
            "{slot} {token}"
        );
    }
}

#[test]
fn a_near_miss_through_a_prefix_or_a_term_is_refused_as_its_expansion() {
    let context = json!({
        "S231": S231_NS,
        "s": "HTTP://data.ashrae.org/S231#",
        "lower": "https://data.ashrae.org/s231/",
        "Ext": "http://data.ashrae.org:80/s231#ExtensionBlock"
    });
    for (token, expanded, written, term) in [
        (
            "s:ExtensionBlock",
            "HTTP://data.ashrae.org/S231#ExtensionBlock",
            "HTTP://data.ashrae.org/S231#",
            "ExtensionBlock",
        ),
        (
            "lower:Block",
            "https://data.ashrae.org/s231/Block",
            "https://data.ashrae.org/s231/",
            "Block",
        ),
        (
            "Ext",
            "http://data.ashrae.org:80/s231#ExtensionBlock",
            "http://data.ashrae.org:80/s231#",
            "ExtensionBlock",
        ),
    ] {
        let doc = with(document(context.clone()), SUB, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            [near_miss(SUB, "@type", expanded, written, term)],
            "{token}"
        );
    }
}

#[test]
fn the_s231_prefix_in_another_case_is_refused_where_the_context_does_not_bind_it() {
    // Unbound, `s231:` is an IRI of the scheme `s231`, and a long s for the `S` is no scheme at
    // all: either way the token is kept as written and read as no S231 type.
    for context in [json!({}), json!({ "S231": S231_NS })] {
        for prefix in ["s231", "\u{17F}231"] {
            for term in ["ExtensionBlock", "Block", "Blok", ""] {
                let token = format!("{prefix}:{term}");
                let doc = with(document(context.clone()), SUB, "@type", json!(token));
                assert_eq!(
                    refusal(&doc),
                    [prefix_case(SUB, "@type", &token, prefix, term)],
                    "{token} under {context}"
                );
            }
        }
    }
    // On a connector's type and its data type too.
    let doc = with(base(), OUT, "@type", json!("s231:RealOutput"));
    assert_eq!(
        refusal(&doc),
        [prefix_case(
            OUT,
            "@type",
            "s231:RealOutput",
            "s231",
            "RealOutput"
        )]
    );
    let doc = with(
        base(),
        OUT,
        "S231:isOfDataType",
        json!({ "@id": "s231:Real" }),
    );
    assert_eq!(
        refusal(&doc),
        [prefix_case(
            OUT,
            "S231:isOfDataType",
            "s231:Real",
            "s231",
            "Real"
        )]
    );
}

#[test]
fn a_bound_prefix_in_another_case_is_read_through_its_binding() {
    // Bound to the S231 namespace it is that namespace: read, and held to the vocabulary.
    let same = json!({ "S231": S231_NS, "s231": S231_NS });
    assert_eq!(
        loads(&with(
            document(same.clone()),
            SUB,
            "@type",
            json!("s231:Block")
        )),
        1
    );
    let diags = refusal(&with(document(same), SUB, "@type", json!("s231:Blok")));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::MalformedDocument);
    // Bound to another namespace it is that namespace's class, which a composite does not read.
    let other = json!({ "S231": S231_NS, "s231": "http://example.org/s231#" });
    assert_eq!(
        loads(&with(
            document(other),
            SUB,
            "@type",
            json!("s231:ExtensionBlock")
        )),
        1
    );
}

#[test]
fn what_only_resembles_the_s231_namespace_otherwise_still_loads() {
    // Another namespace's class: no rule reads a composite's own class (no shape, no
    // resolution), and these spellings are no near miss of the S231 namespace.
    let context = json!({ "S231": S231_NS, "ex": "http://example.org#" });
    for token in [
        "http://www.data.ashrae.org/S231#ExtensionBlock",
        "http://data.ashrae.org:8080/S231#ExtensionBlock",
        "https://data.ashrae.org:80/S231#ExtensionBlock",
        "http://user@data.ashrae.org/S231#ExtensionBlock",
        "ftp://data.ashrae.org/S231#ExtensionBlock",
        "http://data.ashrae.org/./S231#ExtensionBlock",
        "http://data.ashrae.org/S231x#ExtensionBlock",
        "http://data.ashrae.org/s2310/ExtensionBlock",
        "http://data.ashrae.org/%53231#ExtensionBlock",
        "http://data.ashrae.org/\u{17F}231#ExtensionBlock",
        "http://example.org/S231#ExtensionBlock",
        "http://example.org#ExtensonBlock",
        "ex:Blok",
        "S2310:ExtensionBlock",
        "s232:ExtensionBlock",
        "Ss231:ExtensionBlock",
        "urn:s231:ExtensionBlock",
    ] {
        let doc = with(document(context.clone()), SUB, "@type", json!(token));
        assert_eq!(loads(&doc), 1, "{token}");
    }
}

#[test]
fn each_token_is_one_refusal_and_an_invisible_character_is_reported_alone() {
    // Two look-alikes and a right type on one node: one refusal each, nothing for the third.
    let doc = with(
        base(),
        SUB,
        "@type",
        json!([
            "HTTP://data.ashrae.org/S231#Block",
            "S231:Block",
            "s231:Block"
        ]),
    );
    let diags = refusal(&doc);
    assert_eq!(diags.len(), 2, "{diags:?}");
    for expected in [
        near_miss(
            SUB,
            "@type",
            "HTTP://data.ashrae.org/S231#Block",
            "HTTP://data.ashrae.org/S231#",
            "Block",
        ),
        prefix_case(SUB, "@type", "s231:Block", "s231", "Block"),
    ] {
        assert!(diags.contains(&expected), "{expected:?} in {diags:?}");
    }
    // A format character as well: that refusal alone (GitHub #641), one defect, one diagnostic.
    let token = "HTTP://data.ashrae.org/S231#Ext\u{200B}ensionBlock";
    let diags = refusal(&with(base(), SUB, "@type", json!(token)));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::MalformedDocument);
}

#[test]
fn a_megabyte_of_term_separators_or_prefix_is_quoted_as_an_identifier_or_costs_nothing() {
    // A megabyte of term after a near miss, and a megabyte of separators: each message quotes
    // the token, namespace and term separately at the 512-byte identifier limit.
    let term = "B".repeat(1 << 20);
    let token = format!("HTTP://data.ashrae.org/S231#{term}");
    let diags = refusal(&with(base(), SUB, "@type", json!(token)));
    let quoted = format!("HTTP://data.ashrae.org/S231#{}…", "B".repeat(481));
    assert_eq!(
        diags,
        [near_miss(
            SUB,
            "@type",
            &quoted,
            "HTTP://data.ashrae.org/S231#",
            &format!("{}…", "B".repeat(509))
        )]
    );
    let token = format!("HTTP://data.ashrae.org/S231{}Block", "#/".repeat(1 << 19));
    let diags = refusal(&with(base(), SUB, "@type", json!(token)));
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert!(diags[0].message.len() < 2048, "{}", diags[0].message.len());
    // A megabyte before the first `:` is no case of `S231` and loads; the prefix is read no
    // further than a case variant of `S231:` reaches (counted in the crate's unit tests).
    let long = format!("{}:Block", "s".repeat(1 << 20));
    assert_eq!(loads(&with(base(), SUB, "@type", json!(long))), 1);
}

#[test]
fn a_look_alike_with_surrounding_whitespace_is_one_whitespace_refusal() {
    // Leading whitespace kept these from expanding or being read as an IRI at all, so they
    // loaded; trailing whitespace was refused with a spelling that kept the space. Each is now
    // one refusal, and the spelling it offers is the trimmed token's.
    let context = json!({
        "S231": S231_NS,
        "s": "HTTP://data.ashrae.org/S231#",
        "t": "s231:foo#"
    });
    for (written, term, place) in [
        (
            "HTTP://data.ashrae.org/S231#ExtensionBlock",
            "ExtensionBlock",
            "in `HTTP://data.ashrae.org/S231#`".to_owned(),
        ),
        (
            "http://data.ashrae.org/s231#ExtensionBlock",
            "ExtensionBlock",
            "in `http://data.ashrae.org/s231#`".to_owned(),
        ),
        (
            "https://data.ashrae.org:443/s231/Block",
            "Block",
            "in `https://data.ashrae.org:443/s231/`".to_owned(),
        ),
        ("s231:ExtensionBlock", "ExtensionBlock", after("s231")),
        ("\u{17F}231:Real", "Real", after("\u{17F}231")),
        // Through a prefix bound to a near miss, and a term whose binding begins `s231:`.
        (
            "s:ExtensionBlock",
            "ExtensionBlock",
            "in `HTTP://data.ashrae.org/S231#`".to_owned(),
        ),
        ("t:Block", "foo#Block", after("s231")),
    ] {
        for token in padded(written) {
            let doc = with(document(context.clone()), SUB, "@type", json!(token));
            assert_eq!(
                refusal(&doc),
                [padded_look_alike(SUB, &token, term, &place)],
                "{token:?}"
            );
        }
    }
    // On a connector's data type too.
    let doc = with(
        base(),
        OUT,
        "S231:isOfDataType",
        json!({ "@id": " s231:Real" }),
    );
    let diags = refusal(&doc);
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::MalformedDocument);
    assert!(
        diags[0].message.ends_with("write it as `S231:Real`"),
        "{}",
        diags[0].message
    );
    // Whitespace inside the term too: no spelling is offered.
    for (token, place) in [
        (
            " HTTP://data.ashrae.org/S231#Ext Block",
            "in `HTTP://data.ashrae.org/S231#`".to_owned(),
        ),
        ("s231:Ext Block ", after("s231")),
    ] {
        let doc = with(base(), SUB, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            [Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "@type {token:?} on node `{SUB}` carries surrounding whitespace, and \
                     whitespace inside it too, so as written it names no term {place}; write the \
                     S231 term with no whitespace"
                ),
            )
            .with_subject(SUB)],
            "{token:?}"
        );
    }
    // A look-alike whose trimmed term is empty names no term, and is offered no spelling (the
    // delta review of GitHub #839).
    for (token, place) in [
        (" s231:", after("s231")),
        (
            "HTTP://data.ashrae.org/S231# ",
            "in `HTTP://data.ashrae.org/S231#`".to_owned(),
        ),
    ] {
        let doc = with(base(), SUB, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            [Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "@type {token:?} on node `{SUB}` carries surrounding whitespace; without it, \
                     it names no term {place}; write the type as `S231:` followed by the term it \
                     means"
                ),
            )
            .with_subject(SUB)],
            "{token:?}"
        );
    }
    // What is no look-alike once trimmed loaded with its whitespace; as written it is no absolute
    // IRI, so it is refused as relative (issue #636).
    for token in [" http://example.org#Block", "ex:Block ", " S2310:Block "] {
        let doc = with(base(), SUB, "@type", json!(token));
        assert_eq!(refusal(&doc), [padded_relative(SUB, token)], "{token:?}");
    }
}

/// The `relative-iri` refusal of the `@type` token `token` on `owner`, which carries surrounding
/// whitespace that no rule of the S231 vocabulary reads past.
fn padded_relative(owner: &str, token: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::RelativeIri,
        format!(
            "@type {token:?} on node `{owner}` carries surrounding whitespace, which no IRI holds, \
             so it is a relative IRI reference, and the document declares no @base to resolve it \
             against; write the type as an absolute IRI, or as a compact IRI under a prefix the \
             @context binds"
        ),
    )
    .with_subject(owner)
}

#[test]
fn a_padded_case_variant_prefix_bound_elsewhere_is_judged_alike_whichever_side_the_pad_is_on() {
    // The delta review of GitHub #839: with `s231` bound to another namespace, the leading pad
    // and both pads loaded while a trailing space or no-break space was refused as the S231
    // prefix in another case. Trimmed, each is that namespace's class, which is no look-alike;
    // as written each is relative, so all four are refused alike, and the unpadded token,
    // read through its binding, loads.
    let context = json!({ "S231": S231_NS, "s231": "http://example.org/s#" });
    let doc = with(document(context.clone()), SUB, "@type", json!("s231:Block"));
    assert_eq!(loads(&doc), 1);
    for token in [
        " s231:Block",
        " s231:Block\t",
        "s231:Block ",
        "s231:Block\u{a0}",
    ] {
        let doc = with(document(context.clone()), SUB, "@type", json!(token));
        assert_eq!(refusal(&doc), [padded_relative(SUB, token)], "{token:?}");
    }
}

#[test]
fn a_prefix_in_another_case_that_no_binding_expanded_is_refused_in_words_true_either_way() {
    // The `@context` binds `s231` here, and still the token is not read through it: whitespace
    // after the `:` keeps a compact IRI from expanding, and `//` after it is never split.
    for (token, context, term) in [
        (
            "s231:Ext Block",
            json!({ "S231": S231_NS, "s231": S231_NS }),
            "Ext Block",
        ),
        (
            "s231://example.org/Block",
            json!({ "S231": S231_NS, "s231": "http://example.org/s#" }),
            "//example.org/Block",
        ),
    ] {
        let doc = with(document(context), SUB, "@type", json!(token));
        assert_eq!(
            refusal(&doc),
            [prefix_case(SUB, "@type", token, "s231", term)],
            "{token}"
        );
    }
    // A near miss whose term holds whitespace is offered no spelling either.
    let token = "HTTP://data.ashrae.org/S231#Ext Block";
    assert_eq!(
        refusal(&with(base(), SUB, "@type", json!(token))),
        [Diagnostic::error(
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "@type `{token}` on node `{SUB}` is in `HTTP://data.ashrae.org/S231#`; the S231 \
                 vocabulary is read only in `{S231_NS}`; write the S231 term with no whitespace"
            ),
        )
        .with_subject(SUB)]
    );
}

#[test]
fn a_padded_token_is_joined_only_where_its_first_bytes_may_be_a_look_alike() {
    // 20,000 padded tokens through a binding of 64 KiB under another host would be 1.3 GB if
    // joined: none is. Each is relative as written (issue #636), so each is one refusal that
    // quotes the token, and none is the budget's.
    let other = format!("http://example.org/{}#", "p".repeat(64 * 1024));
    let mut doc = with(
        document(json!({ "S231": S231_NS, "a": other })),
        SUB,
        "@type",
        json!(
            (0..20_000)
                .map(|i| format!(" a:k{i:05}"))
                .chain(["S231:Block".to_owned()])
                .collect::<Vec<_>>()
        ),
    );
    let diags = refusal(&doc);
    assert_eq!(diags.len(), 20_000);
    assert_eq!(diags[0], padded_relative(SUB, " a:k00000"));
    assert!(diags.iter().all(|d| d.code == DiagCode::RelativeIri));
    // Under the S231 host each is joined, through the 8 MiB expansion budget, to see whether it
    // is a look-alike: none is (its path is no case of `/S231`), so each that fits is relative as
    // written. Each join adds 65,561 bytes (the 65,563-byte binding and `k000`, less the trimmed
    // token's 6), so 127 fit in 8,388,608 and the 128th is the budget's refusal, after which
    // nothing is read.
    let hosted = format!("http://data.ashrae.org:80/{}#", "p".repeat(64 * 1024));
    doc = with(
        document(json!({ "S231": S231_NS, "a": hosted })),
        SUB,
        "@type",
        json!((0..200).map(|i| format!(" a:k{i:03}")).collect::<Vec<_>>()),
    );
    let codes: Vec<DiagCode> = refusal(&doc).iter().map(|d| d.code).collect();
    assert_eq!(codes.len(), 128, "{codes:?}");
    assert_eq!(
        codes
            .iter()
            .filter(|code| **code == DiagCode::RelativeIri)
            .count(),
        127
    );
    assert_eq!(
        codes
            .iter()
            .filter(|code| **code == DiagCode::ResourceLimitExceeded)
            .count(),
        1
    );
}
