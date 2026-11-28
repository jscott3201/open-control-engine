//! A nested composite's own boundary port is read for its unit through the facade (issue #651;
//! owner ruling of 2026-11-28).
//!
//! `oce-cxf`'s `resolve_nested_boundary_terms.rs` pins the reader's refusals. Here the same rule
//! is held to what a host sees through `Engine::load_cxf`: the issue's repro is refused, a
//! nested port's term never moves the content id or a point's unit, and a disagreement no
//! nested port declares in still reaches the §7.10 gate, which refuses it.

use oce_api::{DiagCode, Engine};
use serde_json::{Value as Json, json};

const NESTED_INPUT: &str = "http://example.org#M.sub.u";
const NESTED_OUTPUT: &str = "http://example.org#M.sub.y";
const INNER_INPUT: &str = "http://example.org#M.sub.gain.u";
const INNER_OUTPUT: &str = "http://example.org#M.sub.gain.y";
const POST_INPUT: &str = "http://example.org#M.post.u";

fn id(local: &str) -> String {
    format!("http://example.org#M.{local}")
}

/// The Rule 6 example of the composite-subset contract: a root input reaches a gain through
/// the nested composite `sub`, whose output drives a second gain and, through it, the root
/// output. No node carries a term.
fn document() -> Json {
    let reference = |local: &str| json!({ "@id": id(local) });
    let port = |local: &str, kind: &str, to: Option<&str>| {
        let mut node = json!({ "@id": id(local), "@type": format!("S231:Real{kind}") });
        if let Some(to) = to {
            node["S231:isConnectedTo"] = reference(to);
        }
        node
    };
    let gain = |local: &str| {
        json!({
            "@id": id(local),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter",
            "S231:hasParameter": reference(&format!("{local}.k")),
            "S231:hasInput": reference(&format!("{local}.u")),
            "S231:hasOutput": reference(&format!("{local}.y"))
        })
    };
    json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": [
            {
                "@id": "http://example.org#M",
                "@type": "S231:Block",
                "S231:containsBlock": [reference("sub"), reference("post")],
                "S231:hasInput": reference("u"),
                "S231:hasOutput": reference("y")
            },
            port("u", "Input", Some("sub.u")),
            port("y", "Output", None),
            {
                "@id": id("sub"),
                "@type": "http://example.org#Vendor.Sub",
                "S231:containsBlock": reference("sub.gain"),
                "S231:hasInput": reference("sub.u"),
                "S231:hasOutput": reference("sub.y")
            },
            port("sub.u", "Input", Some("sub.gain.u")),
            port("sub.y", "Output", Some("post.u")),
            gain("sub.gain"),
            { "@id": id("sub.gain.k"), "S231:value": 2.0 },
            port("sub.gain.u", "Input", None),
            port("sub.gain.y", "Output", Some("sub.y")),
            gain("post"),
            { "@id": id("post.k"), "S231:value": 3.0 },
            port("post.u", "Input", None),
            port("post.y", "Output", Some("y"))
        ]
    })
}

/// `doc` with `S231:unit` set to `unit` on the node `node`.
fn with_unit(mut doc: Json, node: &str, unit: &str) -> Json {
    doc["@graph"]
        .as_array_mut()
        .expect("@graph")
        .iter_mut()
        .find(|entry| entry["@id"] == node)
        .unwrap_or_else(|| panic!("no node `{node}`"))["S231:unit"] = json!(unit);
    doc
}

fn load(doc: &Json) -> Engine {
    let mut engine = Engine::new();
    engine
        .load_cxf(&serde_json::to_vec(doc).expect("serialize"))
        .unwrap_or_else(|error| panic!("expected a load: {error}"));
    engine
}

/// Every error of the refusal of `doc`, as `(code, subject)`.
fn refusal(doc: &Json) -> Vec<(DiagCode, Option<String>)> {
    let error = Engine::new()
        .load_cxf(&serde_json::to_vec(doc).expect("serialize"))
        .expect_err("the engine refuses it");
    error
        .all_diagnostics()
        .filter(|diag| diag.is_error())
        .map(|diag| (diag.code, diag.subject.as_deref().map(str::to_owned)))
        .collect()
}

/// The unit of every point of `engine`, by path.
fn units(engine: &Engine) -> Vec<(String, Option<String>)> {
    engine
        .point_list(None)
        .expect("the point list")
        .into_iter()
        .map(|point| (point.path, point.unit))
        .collect()
}

#[test]
fn kelvin_on_the_nested_input_against_celsius_behind_it_is_refused_at_load() {
    let doc = with_unit(
        with_unit(document(), NESTED_INPUT, "K"),
        INNER_INPUT,
        "degC",
    );
    assert_eq!(
        refusal(&doc),
        [(
            DiagCode::UnitQuantityMismatch,
            Some(NESTED_INPUT.to_owned())
        )]
    );
    let doc = with_unit(
        with_unit(document(), NESTED_OUTPUT, "K"),
        POST_INPUT,
        "degC",
    );
    assert_eq!(
        refusal(&doc),
        [(
            DiagCode::UnitQuantityMismatch,
            Some(NESTED_OUTPUT.to_owned())
        )]
    );
}

#[test]
fn a_nested_port_s_unit_moves_no_content_id_and_no_point_s_unit() {
    // Nothing is propagated from a nested port: with a unit there alone, or one that agrees
    // with its neighbours, the model is the one the document has without it.
    let plain = load(&document());
    for node in [NESTED_INPUT, NESTED_OUTPUT] {
        let alone = load(&with_unit(document(), node, "K"));
        assert_eq!(
            alone.content_id().unwrap(),
            plain.content_id().unwrap(),
            "{node}"
        );
        assert_eq!(units(&alone), units(&plain), "{node}");
    }
    let leaf = with_unit(document(), INNER_INPUT, "K");
    let agreeing = with_unit(leaf.clone(), NESTED_INPUT, "K");
    assert_eq!(
        load(&agreeing).content_id().unwrap(),
        load(&leaf).content_id().unwrap()
    );
    assert_eq!(units(&load(&agreeing)), units(&load(&leaf)));
}

#[test]
fn a_disagreement_no_nested_port_declares_in_is_refused_by_the_unit_gate() {
    // The reader compares only where a nested port declares the term. Across a nested output
    // that declares nothing, the two connectors meet in the loaded model, and the gate refuses
    // them about the driving output, as it always has.
    let doc = with_unit(with_unit(document(), INNER_OUTPUT, "K"), POST_INPUT, "degC");
    assert_eq!(
        refusal(&doc),
        [(
            DiagCode::UnitQuantityMismatch,
            Some(INNER_OUTPUT.to_owned())
        )]
    );
}
