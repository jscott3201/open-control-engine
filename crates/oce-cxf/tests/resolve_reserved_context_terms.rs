//! An empty `@context` term and the term `_` are refused where the context is read (issue #612,
//! owner ruling of 2026-12-01).
//!
//! JSON-LD 1.1 refuses an empty term ("If term is the empty string (""), an invalid term
//! definition error has been detected", Create Term Definition, step 2), and reads a `_:` value as
//! a blank node identifier, never through a term (IRI Expansion). The engine accepted both, so
//! under `"": "http://example.org#"` an `@id` spelled `:R.con` loaded, under
//! `"": "http://data.ashrae.org/S231#"` the key `:unit` was read as `S231:unit`, and under
//! `"_": "http://example.org#"` the type `_:Buildings.Controls.OBC.CDL.Reals.Sources.Constant`
//! loaded as that class. A context refusal returns alone, before any token is read.
//!
//! Every refusal is pinned as the complete diagnostic list, each message stated by hand.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as Json, json};

const S231_NS: &str = "http://data.ashrae.org/S231#";
const CONSTANT: &str = "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant";

/// A root holding one `Constant` `con`, whose `@id` and reference are `con` and whose type is
/// `class`, under `context`.
fn document(context: Json, con: &str, class: &str) -> Json {
    json!({
        "@context": context,
        "@graph": [
            { "@id": "http://example.org#R", "@type": "S231:Block",
              "S231:containsBlock": { "@id": con } },
            { "@id": con, "@type": class,
              "S231:hasParameter": { "@id": "http://example.org#R.con.k" },
              "S231:hasOutput": { "@id": "http://example.org#R.con.y" } },
            { "@id": "http://example.org#R.con.k", "S231:value": 1.0 },
            { "@id": "http://example.org#R.con.y", "@type": "S231:RealOutput",
              "S231:isOfDataType": { "@id": "S231:Real" } }
        ]
    })
}

fn import(doc: &Json) -> Result<usize, CxfError> {
    let bytes = serde_json::to_vec(doc).expect("serialize");
    import_cxf(&bytes, &ResolveOptions::default()).map(|(graph, _)| graph.blocks.len())
}

fn refusal(doc: &Json) -> Vec<Diagnostic> {
    match import(doc) {
        Err(CxfError::Validation {
            diagnostics: diags, ..
        }) => diags,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn empty_term() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "@context term `` is empty; JSON-LD 1.1 refuses an empty term (Create Term Definition, \
         step 2: an invalid term definition), and through it a token with an empty prefix (`:x`) \
         would expand; remove the term",
    )
    .with_subject(String::new())
}

fn blank_node_term(binding: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::NonSubsetConstruct,
        format!(
            "@context term `_` {binding}; JSON-LD 1.1 reads a `_:` token as a blank node \
             identifier, never through a term, and blank nodes are outside the subset this engine \
             reads; remove the term"
        ),
    )
    .with_subject("_".to_owned())
}

#[test]
fn the_controls_load() {
    let context = json!({ "S231": S231_NS });
    assert_eq!(
        import(&document(context, "http://example.org#R.con", CONSTANT)).expect("loads"),
        1
    );
}

#[test]
fn an_empty_term_is_refused_and_nothing_is_read_through_it() {
    // The issue's reproduction: `:R.con` loaded as `http://example.org#R.con`.
    let context = json!({ "S231": S231_NS, "": "http://example.org#" });
    assert_eq!(
        refusal(&document(context, ":R.con", CONSTANT)),
        [empty_term()]
    );
    // In any map of a list context, under any binding.
    for context in [
        json!([{ "S231": S231_NS }, { "": "http://example.org#" }]),
        json!([{ "": "http://example.org#" }, { "S231": S231_NS }]),
        json!({ "S231": S231_NS, "": S231_NS }),
        json!({ "S231": S231_NS, "": 5 }),
    ] {
        let doc = document(context.clone(), "http://example.org#R.con", CONSTANT);
        assert_eq!(refusal(&doc), [empty_term()], "{context}");
    }
    // Under `""` bound to the S231 namespace the key `:unit` was read as `S231:unit`.
    let mut doc = document(
        json!({ "S231": S231_NS, "": S231_NS }),
        "http://example.org#R.con",
        CONSTANT,
    );
    doc["@graph"][3][":unit"] = json!("K");
    assert_eq!(refusal(&doc), [empty_term()]);
}

#[test]
fn the_term_underscore_is_refused_and_a_blank_node_token_stays_relative() {
    // The type loaded as `Constant` through `_`.
    let class = "_:Buildings.Controls.OBC.CDL.Reals.Sources.Constant";
    let context = json!({ "S231": S231_NS, "_": "http://example.org#" });
    assert_eq!(
        refusal(&document(context, "http://example.org#R.con", class)),
        [blank_node_term("binds `http://example.org#`")]
    );
    // Whatever it is bound to, the term is refused for its name alone.
    let context = json!({ "S231": S231_NS, "_": { "@id": "http://example.org#" } });
    assert_eq!(
        refusal(&document(context, "http://example.org#R.con", CONSTANT)),
        [blank_node_term("is defined")]
    );
    // This binding fits the identifier limit and is quoted whole.
    let long = format!("http://example.org/{}#", "x".repeat(200));
    let context = json!({ "S231": S231_NS, "_": long });
    let quoted = format!("binds `{long}`");
    assert_eq!(
        refusal(&document(context, "http://example.org#R.con", CONSTANT)),
        [blank_node_term(&quoted)]
    );
    // With no `_` term, a `_:` token is no absolute IRI: relative, as before.
    let context = json!({ "S231": S231_NS });
    assert_eq!(
        refusal(&document(context, "http://example.org#R.con", class)),
        [Diagnostic::error(
            DiagCode::RelativeIri,
            format!(
                "@type `{class}` on node `http://example.org#R.con` is a relative IRI reference, \
                 and the document declares no @base to resolve it against; write the type as an \
                 absolute IRI, or as a compact IRI under a prefix the @context binds"
            ),
        )
        .with_subject("http://example.org#R.con")]
    );
}

#[test]
fn neighbouring_term_names_are_still_read() {
    // A one-character term, a term that begins with `_`, and a term `__` are ordinary terms.
    for term in ["x", "_x", "__"] {
        let mut context = json!({ "S231": S231_NS });
        context[term] = json!("http://example.org#");
        let con = format!("{term}:R.con");
        assert_eq!(
            import(&document(context, &con, CONSTANT)).expect("loads"),
            1,
            "{term}"
        );
    }
}
