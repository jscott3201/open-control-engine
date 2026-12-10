//! Four Assert instances sharing a grounded message and one Boolean boundary input.

use serde_json::json;

pub(crate) fn assertions_with_shared_message(message_bytes: usize) -> Vec<u8> {
    let assertion = include_str!("../fixtures/assertion_model.jsonld");
    let mut doc: serde_json::Value = serde_json::from_str(assertion).unwrap();
    let nodes = doc["@graph"].as_array_mut().unwrap();
    assert!(message_bytes.is_multiple_of("🌡".len()));
    nodes[2]["S231:value"] = json!(format!("\"{}\"", "🌡".repeat(message_bytes / 4)));
    for name in ["second", "third", "fourth"] {
        let block = format!("urn:assert#{name}");
        let mut check = nodes[1].clone();
        check["@id"] = json!(block);
        check["S231:hasInput"] = json!({"@id": format!("{block}.u")});
        let mut port = nodes[3].clone();
        port["@id"] = json!(format!("{block}.u"));
        nodes[0]["S231:containsBlock"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id": block}));
        nodes[7]["S231:isConnectedTo"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id": format!("{block}.u")}));
        nodes.extend([check, port]);
    }
    serde_json::to_vec(&doc).unwrap()
}
