//! A program the size of an air handler, put together from the vendored Guideline 36 sequences.
//!
//! No complete air-handler program is in the repository. The eight sequences a multizone air
//! handler with a relief damper runs are, each as a document of its own. Here they are the eight
//! composites of one root, which has every boundary point of each as its own. Nothing wires one
//! sequence to another, and no name inside a sequence gets longer for being part of a larger
//! document, so a real program of the same blocks spells more.

use serde_json::{Value, json};

const ROOT: &str = "http://example.org#air_handler";

const SEQUENCES: [&[u8]; 8] = [
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/multizone_vav_supply_fan.jsonld"),
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/multizone_vav_supply_signals.jsonld"),
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/multizone_vav_supply_temperature.jsonld"),
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/multizone_vav_outdoor_airflow_ahu.jsonld"),
    include_bytes!(
        "../../../oce-cxf/tests/fixtures/g36/multizone_vav_economizer_controller_single_damper_relief_damper_fixed_21.jsonld"
    ),
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/multizone_vav_freeze_protection.jsonld"),
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/multizone_vav_plant_requests.jsonld"),
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/multizone_vav_relief_damper.jsonld"),
];

/// The members of `node` under `key`, which JSON-LD writes as a list or as the one value.
fn members(node: &Value, key: &str) -> Vec<Value> {
    match node.get(key) {
        None => Vec::new(),
        Some(Value::Array(list)) => list.clone(),
        Some(one) => vec![one.clone()],
    }
}

/// The document.
pub(crate) fn document() -> Vec<u8> {
    let mut graph = Vec::new();
    let mut sequences = Vec::new();
    let mut ports = [Vec::new(), Vec::new()];
    let mut context = None;
    for sequence in SEQUENCES {
        let mut document: Value = serde_json::from_slice(sequence).unwrap();
        let of_this = document["@context"].take();
        assert_eq!(context.get_or_insert(of_this.clone()), &of_this);
        let nodes = document["@graph"].as_array_mut().unwrap();
        // The sequence itself is the container that no other node contains.
        let contained: Vec<Value> = nodes
            .iter()
            .flat_map(|node| members(node, "S231:containsBlock"))
            .map(|child| child["@id"].clone())
            .collect();
        let itself = nodes
            .iter()
            .find(|node| {
                node.get("S231:containsBlock").is_some() && !contained.contains(&node["@id"])
            })
            .unwrap()
            .clone();
        sequences.push(json!({ "@id": itself["@id"] }));
        for (key, ports) in ["S231:hasInput", "S231:hasOutput"].iter().zip(&mut ports) {
            for member in members(&itself, key) {
                let inner = nodes
                    .iter_mut()
                    .find(|node| node["@id"] == member["@id"])
                    .unwrap();
                let (_, name) = inner["@id"].as_str().unwrap().split_once('#').unwrap();
                let id = format!("{ROOT}.{}", name.replace('.', "_"));
                let mut port = json!({
                    "@id": id,
                    "@type": inner["@type"],
                    "S231:isOfDataType": inner["S231:isOfDataType"],
                });
                if *key == "S231:hasInput" {
                    port["S231:isConnectedTo"] = json!({ "@id": inner["@id"] });
                } else {
                    let mut targets = members(inner, "S231:isConnectedTo");
                    targets.push(json!({ "@id": id }));
                    inner["S231:isConnectedTo"] = targets.into();
                }
                ports.push(json!({ "@id": id }));
                graph.push(port);
            }
        }
        graph.append(nodes);
    }
    let [inputs, outputs] = ports;
    graph.insert(
        0,
        json!({
            "@id": ROOT,
            "@type": "S231:Block",
            "S231:containsBlock": sequences,
            "S231:hasInput": inputs,
            "S231:hasOutput": outputs,
        }),
    );
    serde_json::to_vec(&json!({ "@context": context.unwrap(), "@graph": graph })).unwrap()
}
