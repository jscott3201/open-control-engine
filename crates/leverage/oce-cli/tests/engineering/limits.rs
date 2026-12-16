//! One long prefix expanded once per alias; a device label controls the last byte.
use super::*;

fn amplified(long: usize, label: usize) -> Vec<u8> {
    let mut d = gain();
    d["@context"]["p"] = json!(format!("http://example.org/{}#", "a".repeat(long)));
    let nodes = d["@graph"].as_array_mut().unwrap();
    nodes[0]["urn:oce:io"] =
        json!(json!({"generatePointlist":true,"controlledDevice":"D".repeat(label)}).to_string());
    nodes[1]["S231:hasOutput"][0]["@id"] = json!("p:driver.y");
    nodes[4]["@id"] = json!("p:driver.y");
    for i in 0..15 {
        let id = format!("urn:gain.y{i}");
        nodes[0]["S231:hasOutput"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":id}));
        nodes[4]["S231:isConnectedTo"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":id}));
        nodes.push(
            json!({"@id":id,"@type":"S231:RealOutput","S231:isOfDataType":{"@id":"S231:Real"}}),
        );
    }
    serde_json::to_vec(&d).unwrap()
}

#[test]
fn selected_spelling_includes_nested_links_envelope_and_final_lf() {
    const LIMIT: usize = 32 * 1024 * 1024;
    let mut lengths = Vec::new();
    for json in [true, false] {
        let mut args = vec!["doc", "--from", "cxf", "-"];
        if json {
            args.push("--json");
        }
        let size = |n, j| {
            let run = oce(&args, &amplified(n, j));
            assert_eq!(run.code, 0, "{}", run.stdout_text());
            assert_eq!(run.stdout.last(), Some(&b'\n'));
            run.stdout.len()
        };
        let base = size(100, 2);
        let slope = size(101, 2) - base;
        // driver twice per declaration (link and alias), once per alias key,
        // and once each for its connector and diagnostic key.
        assert_eq!(slope, 50);
        let n = 100 + (LIMIT - base) / slope;
        let j = 2 + (LIMIT - base) % slope;
        assert_eq!(size(n, j - 1), LIMIT - 1);
        assert_eq!(size(n, j), LIMIT);
        let run = oce(&args, &amplified(n, j + 1));
        assert_eq!(run.code, 2);
        assert!(run.stdout.len() < 512 && run.stderr.is_empty());
        assert_eq!(
            run.report(),
            json!({"command":"doc","errors":[{"code":"report-too-large","detail":"selected stdout exceeds 33554432 bytes","span":null}],"findings":[],"form":"cxf","input":"-","ok":false,"schema":"oce-report/1","tool":"oce"})
        );
        lengths.push(n);
    }
    assert!(lengths[0] < lengths[1]);
}
