//! The document of a nested composite whose leaf output is derived from `hasInstance`, for the
//! tests of synthesized connectors (`resolve_composite_orientation/synthesized.rs`) and for the
//! tests in `src/resolve/cost_tests/` that count what a hostile fan-out of one costs.

use serde_json::{Value, json};

/// `sub`, holding the constant `con`, drives `post.u` through `sub.y`. `con.y` is written as a
/// node when `node_bearing`, and listed in `hasInstance` when `listed_output`.
pub(crate) fn derived_output_document(node_bearing: bool, listed_output: bool) -> Value {
    let model = "http://example.org#derived_output";
    let output = format!("{model}.sub.con.y");
    let mut members = vec![json!({ "@id": format!("{model}.sub.con.k") })];
    if listed_output {
        members.push(json!({ "@id": output.clone() }));
    }
    let mut graph = vec![
        json!({
            "@id": model,
            "@type": "S231:Block",
            "S231:containsBlock": [
                { "@id": format!("{model}.sub") },
                { "@id": format!("{model}.post") }
            ]
        }),
        json!({
            "@id": format!("{model}.sub"),
            "@type": "S231:Block",
            "S231:containsBlock": { "@id": format!("{model}.sub.con") },
            "S231:hasOutput": { "@id": format!("{model}.sub.y") }
        }),
        json!({
            "@id": format!("{model}.sub.y"),
            "@type": "S231:RealOutput",
            "S231:isOfDataType": { "@id": "S231:Real" },
            "S231:isConnectedTo": [
                { "@id": output.clone() },
                { "@id": format!("{model}.post.u") }
            ]
        }),
        json!({
            "@id": format!("{model}.sub.con"),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
            "S231:hasInstance": members
        }),
        json!({
            "@id": format!("{model}.sub.con.k"),
            "@type": "S231:Parameter",
            "S231:isOfDataType": { "@id": "S231:Real" },
            "S231:value": 1.0
        }),
        json!({
            "@id": format!("{model}.post"),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter",
            "S231:hasParameter": { "@id": format!("{model}.post.k") },
            "S231:hasInput": { "@id": format!("{model}.post.u") },
            "S231:hasOutput": { "@id": format!("{model}.post.y") }
        }),
        json!({
            "@id": format!("{model}.post.k"),
            "@type": "S231:Parameter",
            "S231:isOfDataType": { "@id": "S231:Real" },
            "S231:value": 1.0
        }),
        json!({
            "@id": format!("{model}.post.u"),
            "@type": "S231:RealInput",
            "S231:isOfDataType": { "@id": "S231:Real" }
        }),
        json!({
            "@id": format!("{model}.post.y"),
            "@type": "S231:RealOutput",
            "S231:isOfDataType": { "@id": "S231:Real" }
        }),
    ];
    if node_bearing {
        graph.push(json!({
            "@id": output,
            "@type": "S231:RealOutput",
            "S231:isOfDataType": { "@id": "S231:Real" }
        }));
    }
    json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": graph
    })
}

/// The node whose `@id` ends in `suffix`.
pub(crate) fn node_mut<'a>(document: &'a mut Value, suffix: &str) -> &'a mut Value {
    document["@graph"]
        .as_array_mut()
        .expect("@graph")
        .iter_mut()
        .find(|node| {
            node["@id"]
                .as_str()
                .is_some_and(|candidate| candidate.ends_with(suffix))
        })
        .unwrap_or_else(|| panic!("missing node ending in {suffix}"))
}

/// The kind of port a fan-out drives.
#[derive(Clone, Copy)]
pub(crate) enum FanoutTarget {
    LeafInput,
    BoundaryInput,
    BoundaryOutput,
}

/// A derivation-skipped synthesized source whose owner IRI carries `padding` bytes, re-anchored
/// onto `fanout` copies of one target of `target_kind`. Returns the document and the source IRI.
pub(crate) fn skipped_source_fanout(
    target_kind: FanoutTarget,
    padding: usize,
    fanout: usize,
) -> (Value, String) {
    let mut document = derived_output_document(false, false);
    let owner = format!("http://example.org#{}.con", "x".repeat(padding));
    let parameter = format!("{owner}.k");
    let output = format!("{owner}.y");
    node_mut(&mut document, ".sub")["S231:containsBlock"] = json!({ "@id": owner });
    node_mut(&mut document, ".sub.con.k")["@id"] = json!(parameter);
    let instance = node_mut(&mut document, ".sub.con");
    instance["@id"] = json!(owner);
    // Listing the output twice makes the derivation refuse the instance, so its output is a
    // node-less source no connector answers for and whose bytes no budget charges.
    instance["S231:hasInstance"] = json!([
        { "@id": parameter },
        { "@id": output },
        { "@id": output }
    ]);
    let target = match target_kind {
        FanoutTarget::LeafInput => "http://example.org#derived_output.post.u",
        FanoutTarget::BoundaryInput => {
            node_mut(&mut document, "#derived_output")["S231:hasInput"] =
                json!({ "@id": "http://example.org#derived_output.u" });
            push_node(
                &mut document,
                json!({
                    "@id": "http://example.org#derived_output.u",
                    "@type": "S231:RealInput",
                    "S231:isOfDataType": { "@id": "S231:Real" }
                }),
            );
            "http://example.org#derived_output.u"
        }
        FanoutTarget::BoundaryOutput => {
            node_mut(&mut document, "#derived_output")["S231:hasOutput"] =
                json!({ "@id": "http://example.org#derived_output.y" });
            push_node(
                &mut document,
                json!({
                    "@id": "http://example.org#derived_output.y",
                    "@type": "S231:RealOutput",
                    "S231:isOfDataType": { "@id": "S231:Real" }
                }),
            );
            "http://example.org#derived_output.y"
        }
    };
    let mut targets = vec![json!({ "@id": output })];
    targets.extend(std::iter::repeat_n(json!({ "@id": target }), fanout));
    node_mut(&mut document, ".sub.y")["S231:isConnectedTo"] = Value::Array(targets);
    (document, output)
}

fn push_node(document: &mut Value, node: Value) {
    document["@graph"]
        .as_array_mut()
        .expect("@graph")
        .push(node);
}
