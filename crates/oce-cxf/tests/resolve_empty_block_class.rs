//! A block whose `@type` names no class, its fragment empty once the `Buildings.Controls.OBC.`
//! package is taken off, is refused at import as `class-not-found` (issue #612, owner ruling of
//! 2026-12-01).
//!
//! Such a block (`http://example.org#`, `urn:x#`, `…#Buildings.Controls.OBC.`, or `ex:` with `ex`
//! bound) imported through `oce_cxf::import_cxf` with an empty class path: the leaf lookup skipped
//! an empty path, which also stood for a block with no `@type` (refused on its own). Only the
//! facade refused it, later, at the content id; `oce-api`'s `cxf_empty_block_class` pins that it
//! now refuses it at import.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

const CON: &str = "http://example.org#R.con";

/// A root holding one `Constant`-shaped block typed `class`, under `context`.
fn document(context: Json, class: &str) -> Json {
    json!({
        "@context": context,
        "@graph": [
            { "@id": "http://example.org#R", "@type": "S231:Block",
              "S231:containsBlock": { "@id": CON } },
            { "@id": CON, "@type": class,
              "S231:hasParameter": { "@id": "http://example.org#R.con.k" },
              "S231:hasOutput": { "@id": "http://example.org#R.con.y" } },
            { "@id": "http://example.org#R.con.k", "S231:value": 1.0 },
            { "@id": "http://example.org#R.con.y", "@type": "S231:RealOutput",
              "S231:isOfDataType": { "@id": "S231:Real" } }
        ]
    })
}

fn context() -> Json {
    json!({ "S231": "http://data.ashrae.org/S231#", "ex": "http://example.org#" })
}

fn refusal(doc: &Json) -> Vec<Diagnostic> {
    let bytes = serde_json::to_vec(doc).expect("serialize");
    match import_cxf(&bytes, &ResolveOptions::default()) {
        Err(CxfError::Validation {
            diagnostics: diags, ..
        }) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn empty_class(type_iri: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::ClassNotFound,
        format!(
            "`@type` `{type_iri}` names no block class: nothing follows its `#` once the \
             `Buildings.Controls.OBC.` package is taken off"
        ),
    )
    .with_subject(CON)
}

#[test]
fn a_type_with_an_empty_fragment_is_refused_at_import() {
    for (token, expanded) in [
        ("http://example.org#", "http://example.org#"),
        ("urn:x#", "urn:x#"),
        (
            "http://example.org#Buildings.Controls.OBC.",
            "http://example.org#Buildings.Controls.OBC.",
        ),
        ("ex:", "http://example.org#"),
        (
            "ex:Buildings.Controls.OBC.",
            "http://example.org#Buildings.Controls.OBC.",
        ),
    ] {
        assert_eq!(
            refusal(&document(context(), token)),
            [empty_class(expanded)],
            "{token}"
        );
    }
    // The final `#` explains the refusal; this 220-byte IRI is quoted whole.
    let long = format!("http://example.org/{}#", "x".repeat(200));
    assert_eq!(long.len(), 220);
    assert_eq!(refusal(&document(context(), &long)), [empty_class(&long)]);
}

#[test]
fn a_long_economizer_class_path_is_shown_whole() {
    let class = "ASHRAE.G36.AHUs.MultiZone.VAV.Economizers.Subsequences.Limits.Validation.Common_LoopDisable";
    assert!(class.len() >= 90);
    assert_eq!(
        refusal(&document(
            context(),
            &format!("ex:Buildings.Controls.OBC.{class}")
        )),
        [Diagnostic::error(
            DiagCode::ClassNotFound,
            format!("no registered block class for `{class}`")
        )
        .with_subject(CON)]
    );
}

#[test]
fn a_class_after_the_package_or_with_no_hash_keeps_its_own_refusal() {
    // A registered class loads; an unregistered one and a type with no `#` are
    // `no registered block class`, as before.
    let bytes = serde_json::to_vec(&document(
        context(),
        "ex:Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
    ))
    .expect("bytes");
    let _ = import_cxf(&bytes, &ResolveOptions::default()).expect("a registered class loads");
    for (token, class_path) in [
        ("ex:Buildings.Controls.OBC.Nope", "Nope"),
        ("urn:NoHash", "urn:NoHash"),
        ("ex:Buildings.Controls.OBC.CDL.", "CDL."),
    ] {
        assert_eq!(
            refusal(&document(context(), token)),
            [Diagnostic::error(
                DiagCode::ClassNotFound,
                format!("no registered block class for `{class_path}`")
            )
            .with_subject(CON)],
            "{token}"
        );
    }
}
