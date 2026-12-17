//! Invert only the two #1085 naming corrections to compare with the frozen #1098
//! evidence. Derive target positions from the emitted lists, never the cold map.
use serde_json::Value;
use std::collections::BTreeSet;

fn ids(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array()
        .map_or_else(|| std::slice::from_ref(v), Vec::as_slice)
        .iter()
        .filter_map(|r| r["@id"].as_str())
}

pub fn historical(source: &[u8], bytes: &[u8]) -> Vec<u8> {
    let original: Value = serde_json::from_slice(source).unwrap();
    let doc: Value = serde_json::from_slice(bytes).unwrap();
    let nodes = doc["@graph"].as_array().unwrap();
    let root = &nodes[0];
    let authored = original["@graph"].as_array().unwrap();
    let old = authored
        .iter()
        .find(|n| n.get("S231:containsBlock").is_some())
        .unwrap();
    assert_eq!(root["@id"], old["@id"]);
    let inputs: BTreeSet<_> = ids(&root["S231:hasInput"]).collect();
    let targets: BTreeSet<_> = nodes
        .iter()
        .filter(|n| inputs.contains(n["@id"].as_str().unwrap()))
        .flat_map(|n| ids(&n["S231:isConnectedTo"]))
        .collect();
    let mut text = std::str::from_utf8(bytes).unwrap().replace(
        &root["@id"].to_string(),
        "\"urn:open-control:cxf-export:root\"",
    );
    for block in &nodes[1..] {
        for (index, port) in ids(&block["S231:hasInput"]).enumerate() {
            if targets.contains(port) {
                let owner = authored.iter().find(|n| n["@id"] == block["@id"]).unwrap();
                assert!(
                    ids(&owner["S231:hasInput"])
                        .chain(ids(&owner["S231:hasInstance"]))
                        .any(|id| id == port),
                    "{port}"
                );
                let name = block["@id"].as_str().unwrap();
                text = text.replace(&format!("\"{port}\""), &format!("\"{name}.in{index}\""));
            }
        }
    }
    text.into_bytes()
}
