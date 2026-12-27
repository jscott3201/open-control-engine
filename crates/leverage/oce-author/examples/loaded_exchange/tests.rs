//! Hand-written evidence and single-fault controls, independent of the writer.
use super::*;
use oce_api::{Diagnostic, semantic::Dir};
use serde_json::{Value, json};

const MINIMAL: &[u8] = include_bytes!("../../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const LOSS: &[u8] =
    include_bytes!("../../../../oce-cxf/tests/fixtures/enum_deferral_miniature.jsonld");
const A: &str =
    r#"{"language":"OCL-Output","version":"1","format":"text/plain","payload":"\u00e9\t "}"#;
const B: &str = r#"{"language":"OCE-Point","version":"1","format":"application/json","payload":"{ \"name\":\"u\"}"}"#;

fn graph() -> Vec<u8> {
    serde_json::to_vec(&json!({"@context":{"S231":"http://data.ashrae.org/S231#","m":"urn:plant:"},"@graph":[
        {"@id":"m:M","@type":"S231:Block","S231:containsBlock":{"@id":"m:M.add"},
         "urn:oce:io":r#"{"generatePointlist":false}"#,
         "S231:hasInput":[{"@id":"m:M.u"},{"@id":"m:M.unused"}],
         "S231:hasOutput":[{"@id":"m:M.y"},{"@id":"m:M.alias"},{"@id":"m:M.wire"}]},
        {"@id":"m:M.add","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Add",
         "S231:hasInput":[{"@id":"m:M.add.u2"},{"@id":"m:M.add.u1"}],"S231:hasOutput":{"@id":"m:M.add.y"}},
        {"@id":"m:M.add.u2","@type":"S231:RealInput"},
        {"@id":"m:M.add.u1","@type":"S231:RealInput"},
        {"@id":"m:M.add.y","@type":"S231:RealOutput","S231:isConnectedTo":[{"@id":"m:M.y"},{"@id":"m:M.alias"}]},
        {"@id":"m:M.u","@type":"S231:RealInput","urn:oce:semantic-records":format!("[{A},{B},{A}]"),
         "S231:isConnectedTo":[{"@id":"m:M.add.u2"},{"@id":"m:M.add.u1"},{"@id":"m:M.wire"}]},
        {"@id":"m:M.unused","@type":"S231:RealInput"},
        {"@id":"m:M.y","@type":"S231:RealOutput"},
        {"@id":"m:M.alias","@type":"S231:RealOutput","urn:oce:io":r#"{"trend":{"interval":0.125,"enable":false}}"#},
        {"@id":"m:M.wire","@type":"S231:RealOutput"}
    ]})).unwrap()
}

fn product(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    run(raw, &mut out).unwrap();
    out
}

#[test]
fn expanded_fanout_aliases_and_wire_keep_distinct_roles() {
    let raw = graph();
    let out = product(&raw);
    assert_eq!(product(&out), out);
    assert_eq!(product(&raw), out);
    let e = load(&out, Failure::Load).unwrap();
    assert_eq!(e.inventory.root.as_str(), "urn:plant:M");
    let rows = &e.inventory.declarations;
    assert_eq!(rows.len(), 5);
    let row = |key: &str| rows.iter().find(|r| r.key.as_str() == key).unwrap();
    let u = row("urn:plant:M.u");
    assert_eq!(u.direction, Dir::In);
    assert_eq!(
        u.links.iter().map(DomainKey::as_str).collect::<Vec<_>>(),
        [
            "urn:plant:M.add.u1",
            "urn:plant:M.add.u2",
            "urn:plant:M.wire"
        ]
    );
    assert_eq!(row("urn:plant:M.wire").links, std::slice::from_ref(&u.key));
    assert!(row("urn:plant:M.unused").links.is_empty());
    for key in ["urn:plant:M.y", "urn:plant:M.alias"] {
        assert_eq!(
            row(key).driver.as_ref().unwrap().as_str(),
            "urn:plant:M.add.y"
        );
    }
    assert!(row("urn:plant:M.y").settings.is_none());
    assert_eq!(
        row("urn:plant:M.alias")
            .settings
            .unwrap()
            .trend
            .unwrap()
            .interval
            .to_bits(),
        0.125_f64.to_bits()
    );
    assert_eq!(u.records.len(), 3);
    assert_eq!(u.records[0], u.records[2]);
    assert_eq!(u.records[0].payload, "é\t ");
    assert_eq!(u.records[1].payload, r#"{ "name":"u"}"#);
    assert_eq!(e.endpoints.len(), 3);
    assert_eq!(e.endpoints[0].iri.as_ref(), "urn:plant:M.add.u1");
    assert_eq!(e.endpoints[0].port, 0);
}

#[test]
fn equal_execution_id_does_not_hide_changed_opaque_evidence() {
    let raw = graph();
    let changed = String::from_utf8(raw.clone())
        .unwrap()
        .replace("OCL-Output", "Other");
    let first = load(&raw, Failure::Load).unwrap();
    let second = load(changed.as_bytes(), Failure::Load).unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(
        compare(&first, &second, &mut Names::default()),
        Err(Failure::Records)
    );
}

// One long output drives both short Abs inputs and short aliases. Count bytes
// presented to exact dictionary lookup, not elapsed time or allocated copies:
// a repeated scan of shared text need not allocate anything.
fn fanout_cost(width: usize, length: usize) -> usize {
    let targets: Vec<_> = (0..width)
        .map(|i| json!({"@id":format!("urn:a{i}.u")}))
        .collect();
    let aliases: Vec<_> = (0..width)
        .map(|i| json!({"@id":format!("urn:y{i}")}))
        .collect();
    let mut blocks = vec![json!({"@id":"p:c"})];
    let mut nodes = vec![
        json!({"@id":"p:c","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
            "S231:hasParameter":{"@id":"p:c.k"},"S231:hasOutput":{"@id":"p:c.y"}}),
        json!({"@id":"p:c.k","S231:value":1.0}),
        json!({"@id":"p:c.y","@type":"S231:RealOutput",
            "S231:isConnectedTo":([targets,aliases.clone()].concat())}),
    ];
    for i in 0..width {
        let id = format!("urn:a{i}");
        blocks.push(json!({"@id":id}));
        nodes.push(
            json!({"@id":id,"@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Abs",
            "S231:hasInput":{"@id":format!("{id}.u")},"S231:hasOutput":{"@id":format!("{id}.y")}}),
        );
        nodes.push(json!({"@id":format!("{id}.u"),"@type":"S231:RealInput"}));
        nodes.push(json!({"@id":format!("{id}.y"),"@type":"S231:RealOutput"}));
        nodes.push(json!({"@id":format!("urn:y{i}"),"@type":"S231:RealOutput"}));
    }
    nodes.insert(
        0,
        json!({"@id":"urn:root","@type":"S231:Block","S231:containsBlock":blocks,
        "S231:hasOutput":aliases}),
    );
    let raw = serde_json::to_vec(&json!({"@context":{"S231":"http://data.ashrae.org/S231#",
        "p":format!("urn:x:{}", "k".repeat(length))},"@graph":nodes}))
    .unwrap();
    let first = load(&raw, Failure::Load).unwrap();
    let mut second = load(&first.bytes, Failure::Reload).unwrap();
    second.connections.reverse();
    let mut names = Names::default();
    compare(&first, &second, &mut names).unwrap();
    assert_eq!(names.edge_counts, [(width, width, width); 2]);
    assert!(names.lookup_bytes > 0);
    names.lookup_bytes
}

#[test]
fn long_identity_lookup_cost_is_independent_of_fanout() {
    let extra = |n| fanout_cost(n, 8192) - fanout_cost(n, 1024);
    let small = extra(8);
    assert!(small >= 2 * (8192 - 1024));
    assert_eq!(extra(128), small);
}

#[test]
fn each_exchange_dimension_is_checked_before_bytes() {
    let raw = graph();
    let original = load(&raw, Failure::Load).unwrap();
    let check = |failure, edit: fn(&mut Edition)| {
        let mut changed = load(&raw, Failure::Load).unwrap();
        edit(&mut changed);
        assert_eq!(
            compare(&original, &changed, &mut Names::default()),
            Err(failure)
        );
    };
    check(Failure::Root, |e| {
        e.inventory.root = DomainKey::new("urn:other")
    });
    check(Failure::Settings, |e| e.inventory.settings = None);
    check(Failure::Settings, |e| {
        e.inventory.declarations[0].settings = None
    });
    check(Failure::Declaration, |e| {
        e.inventory.declarations.remove(2);
    });
    check(Failure::Declaration, |e| {
        e.inventory.declarations[0].direction = Dir::In
    });
    check(Failure::Declaration, |e| {
        e.inventory.declarations[0].key = DomainKey::new("urn:other")
    });
    check(Failure::Declaration, |e| e.types[0] = ValueType::Boolean);
    check(Failure::Driver, |e| {
        e.inventory.declarations[0].driver = None
    });
    check(Failure::Links, |e| {
        e.inventory.declarations[1].links.remove(0);
    });
    check(Failure::Links, |e| {
        e.inventory.declarations[1]
            .links
            .push(DomainKey::new("urn:plant:M.add.u2"))
    });
    check(Failure::Links, |e| {
        e.inventory.declarations[3].links[0] = DomainKey::new("urn:plant:M.unused")
    });
    check(Failure::Endpoints, |e| {
        e.endpoints.pop();
    });
    check(Failure::Endpoints, |e| {
        e.endpoints[0].owner = "urn:other".into()
    });
    check(Failure::Endpoints, |e| {
        e.endpoints[0].iri = "urn:other".into()
    });
    check(Failure::Endpoints, |e| e.endpoints[0].direction = Dir::Out);
    check(Failure::Endpoints, |e| e.endpoints[0].port = 1);
    check(Failure::Connections, |e| {
        e.connections
            .push((DomainKey::new("a"), DomainKey::new("b")))
    });
    check(Failure::ContentId, |e| {
        e.id = load(MINIMAL, Failure::Load).unwrap().id
    });
    check(Failure::Unstable, |e| e.bytes.push(b' '));
}

#[test]
fn tuple_spelling_order_and_multiplicity_are_exact() {
    let raw = graph();
    let original = load(&raw, Failure::Load).unwrap();
    let mut changed = load(&raw, Failure::Load).unwrap();
    let expected = &original.inventory.declarations[1].records;
    for edit in 0..7 {
        let records = &mut changed.inventory.declarations[1].records;
        records.clone_from(expected);
        match edit {
            0 => records[0].language.push('A'),
            1 => records[0].version.push('0'),
            2 => records[0].format.push('x'),
            3 => records[1].payload.push(' '),
            4 => {
                records.pop();
            }
            5 => records.push(records[0].clone()),
            _ => records.swap(1, 2),
        }
        assert_eq!(
            compare(&original, &changed, &mut Names::default()),
            Err(Failure::Records)
        );
    }
}

fn refuses(raw: &[u8], failure: Failure) {
    let mut output = Vec::new();
    assert_eq!(run(raw, &mut output), Err(failure));
    assert!(output.is_empty());
}

#[test]
fn annotated_fanout_refuses_at_the_declaration_before_general_endpoint_loss() {
    let mut doc: Value = serde_json::from_slice(LOSS).unwrap();
    for n in doc["@graph"].as_array_mut().unwrap() {
        if n["@id"] == "http://example.org#Mini.src.y" {
            n["S231:isConnectedTo"].as_array_mut().unwrap().remove(0);
        }
        if n["@id"] == "http://example.org#Mini.bIn" {
            n["urn:oce:semantic-records"] = json!(format!("[{A}]"));
            n["S231:isConnectedTo"] = json!([{"@id":"http://example.org#Mini.gain.u"},{"@id":"http://example.org#Mini.con.u_s"}]);
        }
    }
    let raw = serde_json::to_vec(&doc).unwrap();
    let mut engine = Engine::new();
    let (_, loaded) = engine.load_cxf(&raw).unwrap();
    let inventory = loaded.model.inventory.unwrap();
    let input = inventory
        .declarations
        .iter()
        .find(|d| d.direction == Dir::In)
        .unwrap();
    assert_eq!(
        input
            .links
            .iter()
            .map(DomainKey::as_str)
            .collect::<Vec<_>>(),
        [
            "http://example.org#Mini.con.u_s",
            "http://example.org#Mini.gain.u"
        ]
    );
    // The PID is deferred; gain survives. Without the annotation the general
    // guard names con.u_s, which would not prove the fan-out declaration path.
    let check = |bytes: &[u8], subject: &str| {
        let mut engine = Engine::new();
        let _ = engine.load_cxf(bytes).unwrap();
        let error = engine.export_cxf().unwrap_err();
        let diagnostics = error.diagnostics();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, DiagCode::IoIdentityLoss);
        assert_eq!(diagnostics[0].subject.as_deref(), Some(subject));
        refuses(bytes, Failure::EndpointLoss);
    };
    check(&raw, "http://example.org#Mini.bIn");
    for node in doc["@graph"].as_array_mut().unwrap() {
        node.as_object_mut()
            .unwrap()
            .remove("urn:oce:semantic-records");
    }
    check(
        &serde_json::to_vec(&doc).unwrap(),
        "http://example.org#Mini.con.u_s",
    );
}

#[test]
fn refusal_never_releases_a_survivor_document() {
    refuses(LOSS, Failure::EndpointLoss);
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MINIMAL).unwrap();
    let mut report = engine.export_cxf().unwrap();
    report
        .warnings
        .push(Diagnostic::warning(DiagCode::ExportDeferred, "partial"));
    assert_eq!(complete(report), Err(Failure::Partial));
}

#[test]
fn missing_or_ambiguous_inventory_cannot_prove_exchange() {
    let mut engine = Engine::new();
    for edit in 0..3 {
        let (_, mut loaded) = engine.load_cxf(&graph()).unwrap();
        match edit {
            0 => loaded.interface = None,
            1 => loaded.model.inventory = None,
            _ => {
                let rows = &mut loaded.model.inventory.as_mut().unwrap().declarations;
                rows[1].key = rows[0].key.clone();
            }
        }
        assert!(matches!(
            edition(
                loaded,
                engine.content_id().unwrap(),
                engine.export_cxf().unwrap().bytes
            ),
            Err(Failure::Unsupported)
        ));
    }
}

#[test]
fn bounded_admission_rejects_malformed_and_unsupported_documents() {
    refuses(b"{", Failure::Load);
    refuses(b"\xff", Failure::Load);
    refuses(b"{}", Failure::Load);
    let mut doc: Value = serde_json::from_slice(&graph()).unwrap();
    doc["@graph"][5]["urn:oce:semantic-records"] =
        json!(format!("[{}]", B.replace("name", "unknown")));
    refuses(&serde_json::to_vec(&doc).unwrap(), Failure::Load);
    let mut raw = MINIMAL.to_vec();
    raw.resize(MAX_CXF_BYTES, b' ');
    assert_eq!(product(&raw), product(MINIMAL));
    raw.push(b' ');
    refuses(&raw, Failure::Oversized);
}
