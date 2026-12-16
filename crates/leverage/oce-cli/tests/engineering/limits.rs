//! Selected output byte limits and cumulative signature limits on real CXF.
use super::*;

// Fixed-size hasInstance members need no graph nodes. The four distinct
// arithmetic signatures add 12 ports to the replicator's 65,525 while the
// source still fits the reader's node, byte and plain-value limits.
fn wide_signatures() -> Vec<u8> {
    use std::fmt::Write;
    const WIDTH: usize = 65524;
    let mut doc = String::from(
        r#"{"@context":{"S231":"http://data.ashrae.org/S231#","c":"http://example.org#Buildings.Controls.OBC.CDL."},"@graph":[
        {"@id":"urn:g","@type":"S231:Block","S231:hasInput":{"@id":"urn:u"},
        "S231:containsBlock":[{"@id":"urn:r"},{"@id":"urn:Add"},{"@id":"urn:Subtract"},{"@id":"urn:Multiply"},{"@id":"urn:Divide"}]},
        {"@id":"urn:u","@type":"S231:RealInput","S231:isConnectedTo":[{"@id":"urn:r.u"}"#,
    );
    let classes = ["Add", "Subtract", "Multiply", "Divide"];
    for c in classes {
        write!(doc, r#",{{"@id":"urn:{c}.u1"}},{{"@id":"urn:{c}.u2"}}"#).unwrap();
    }
    doc.push_str("]},");
    for c in classes {
        write!(doc,r#"{{"@id":"urn:{c}","@type":"c:Reals.{c}","S231:hasInstance":[{{"@id":"urn:{c}.u1"}},{{"@id":"urn:{c}.u2"}},{{"@id":"urn:{c}.y"}}]}},"#).unwrap();
    }
    write!(doc, r#"{{"@id":"urn:r.nout","S231:value":{WIDTH}}},"#).unwrap();
    doc.push_str(r#"{"@id":"urn:r.u","@type":"S231:RealInput"},
        {"@id":"urn:r","@type":"c:Routing.RealScalarReplicator","S231:hasParameter":{"@id":"urn:r.nout"},
        "S231:hasInput":{"@id":"urn:r.u"},"S231:hasOutput":["#);
    for i in 1..=WIDTH {
        if i != 1 {
            doc.push(',');
        }
        write!(doc, r#"{{"@id":"urn:r.y_{i}"}}"#).unwrap();
    }
    doc.push_str("]}");
    for i in 1..=WIDTH {
        write!(doc, r#",{{"@id":"urn:r.y_{i}","@type":"S231:RealOutput"}}"#).unwrap();
    }
    doc.push_str("]}");
    doc.into_bytes()
}

#[test]
fn signature_excess_refuses_doc_but_all_points_still_fit() {
    let input = wide_signatures();
    let doc = oce(&["doc", "--from", "cxf", "-"], &input);
    assert_eq!(doc.code, 2);
    assert!(doc.stderr.is_empty() && doc.stdout.len() < 512);
    assert_eq!(
        doc.report(),
        json!({"command":"doc","errors":[{"at":"input","cause":"scalar-ports-exceeded","code":"class-ports-refused","detail":"resolved scalar ports: attempted 65537, limit 65536; inspect with oce points --all <file>","span":null}],"findings":[],"form":"cxf","input":"-","ok":false,"schema":"oce-report/1","tool":"oce"})
    );
    let all = oce(&["points", "--all", "--from", "cxf", "-"], &input);
    assert_eq!(
        all.code,
        0,
        "{}",
        String::from_utf8_lossy(&all.stdout[..all.stdout.len().min(512)])
    );
    let text = std::str::from_utf8(&all.stdout).unwrap();
    assert!(text.contains("65529 connectors"));
    assert!(text.contains("AO \"urn:r.y_65524\""));
    assert!(all.stderr.is_empty());
}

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
