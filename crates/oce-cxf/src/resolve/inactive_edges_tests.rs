//! The directions [`declared_dirs`] gives inactive ports.

use std::collections::HashMap;

use oce_model::Dir;
use serde_json::json;

use super::declared_dirs;
use crate::dto::{CxfDocument, Node};
use crate::resolve::ResolverDiagnostics;
use crate::resolve::specialize::specialize;

const GAIN: &str = "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter";

/// A root `M` whose parameter `have` is false, with every kind of inactive port: a conditional
/// root input `cu` and output `cy`; a pruned leaf `dis` declaring `u` and `y`, and `both` in
/// both of its lists; a pruned derivation-shaped instance `inst` listing a class input, a class
/// output and a parameter, and leaving its class output `y` to be padded; and an active nested
/// composite `sub` whose own conditional input `cu` is pruned.
fn document() -> CxfDocument {
    let guarded = |id: &str, ty: &str| {
        json!({ "@id": id, "@type": ty,
                "S231:isConditionalComponent": true, "S231:conditionalExpression": "have" })
    };
    let have = |id: &str| {
        json!({ "@id": id, "@type": "S231:Parameter",
                "S231:isOfDataType": { "@id": "S231:Boolean" }, "S231:value": false })
    };
    let mut dis = guarded("M.dis", GAIN);
    dis["S231:hasInput"] = json!([{ "@id": "M.dis.u" }, { "@id": "M.dis.both" }]);
    dis["S231:hasOutput"] = json!([{ "@id": "M.dis.y" }, { "@id": "M.dis.both" }]);
    let mut inst = guarded("M.inst", GAIN);
    inst["S231:hasInstance"] = json!([{ "@id": "M.inst.u" }, { "@id": "M.inst.k" }]);
    serde_json::from_value(json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": [
            { "@id": "M", "@type": "S231:Block",
              "S231:containsBlock": [ { "@id": "M.dis" }, { "@id": "M.inst" }, { "@id": "M.sub" } ],
              "S231:hasInput": [ { "@id": "M.u" }, { "@id": "M.cu" } ],
              "S231:hasOutput": [ { "@id": "M.cy" } ],
              "S231:hasParameter": { "@id": "M.have" } },
            have("M.have"),
            { "@id": "M.u", "@type": "S231:RealInput" },
            guarded("M.cu", "S231:RealInput"),
            guarded("M.cy", "S231:RealOutput"),
            dis,
            inst,
            { "@id": "M.sub", "@type": "S231:Block",
              "S231:containsBlock": { "@id": "M.sub.g" },
              "S231:hasInput": { "@id": "M.sub.cu" },
              "S231:hasParameter": { "@id": "M.sub.have" } },
            have("M.sub.have"),
            guarded("M.sub.cu", "S231:RealInput"),
            { "@id": "M.sub.g", "@type": GAIN }
        ]
    }))
    .expect("document")
}

#[test]
fn every_inactive_port_takes_the_direction_its_declaration_gives_it() {
    let doc = document();
    let by_id: HashMap<&str, &Node> = doc
        .graph
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let mut diags = ResolverDiagnostics::new();
    let (specialization, _) = specialize(&doc, &by_id, &mut diags);
    assert!(diags.is_empty(), "{diags:?}");
    for pruned in [
        "M.cu", "M.cy", "M.dis.u", "M.inst.u", "M.inst.k", "M.sub.cu",
    ] {
        assert!(specialization.is_inactive(pruned), "{pruned} is pruned");
    }

    let dirs = declared_dirs(&doc, "M", &specialization);
    let mut found: Vec<(&str, Option<Dir>)> = dirs.into_iter().collect();
    found.sort_by_key(|(port, _)| *port);
    assert_eq!(
        found,
        [
            // The root's own conditional ports: an input drives the model, an output is driven.
            ("M.cu", Some(Dir::Out)),
            ("M.cy", Some(Dir::In)),
            // Listed by the pruned leaf as an input and as an output: no direction.
            ("M.dis.both", None),
            ("M.dis.u", Some(Dir::In)),
            ("M.dis.y", Some(Dir::Out)),
            // The pruned instance's listed class input; its parameter member is no port, and
            // its unlisted output is never built.
            ("M.inst.u", Some(Dir::In)),
        ],
        "the active root input and the active nested composite's pruned input get no entry"
    );
}
