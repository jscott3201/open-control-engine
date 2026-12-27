//! Independent key, alias and point-list oracles. The optional library proof
//! reads a supplied source graph, never a checked-in copy of a sequence.
use oce_api::{Engine, SignalDomain, engineering::PROPERTY, semantic::Dir};
use serde_json::{Value, json};

fn load(raw: &[u8]) -> Engine {
    let mut e = Engine::new();
    let _ = e.load_cxf(raw).unwrap();
    e
}

fn persisted(raw: &[u8]) -> oce_api::ResolvedModel {
    let (_, loaded) = Engine::new().load_cxf(raw).unwrap();
    let bytes = serde_json::to_vec(&loaded.model).unwrap();
    let rebuilt: oce_api::ResolvedModel = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(rebuilt.inventory, loaded.model.inventory);
    assert_eq!(serde_json::to_vec(&rebuilt).unwrap(), bytes);
    rebuilt
}

#[test]
fn exact_keys_and_requests_survive_both_routes_without_device_filtering() {
    let raw = include_bytes!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
    let expected = [
        "add.u1", "add.u2", "add.y", "con.y", "del.u", "del.y", "gain.u", "gain.y", "gt.u1",
        "gt.y", "uSet", "yAlarm",
    ]
    .map(|name| format!("http://example.org#MinLoop.{name}"));
    for (settings, requested, device) in [
        (None, None, None),
        (Some(r#"{"generatePointlist":false}"#), Some(false), None),
        (Some(r#"{"controlledDevice":"AHU"}"#), None, Some("AHU")),
        (
            Some(r#"{"generatePointlist":true,"controlledDevice":"AHU"}"#),
            Some(true),
            Some("AHU"),
        ),
    ] {
        let mut doc: Value = serde_json::from_slice(raw).unwrap();
        if let Some(text) = settings {
            doc["@graph"][0][PROPERTY] = json!(text);
        }
        let bytes = serde_json::to_vec(&doc).unwrap();
        let engine = load(&bytes);
        for emitted in [
            engine.export_cxf().unwrap().bytes,
            oce_cxf::write_document(&oce_cxf::parse_document(&bytes).unwrap()).unwrap(),
        ] {
            let e = load(&emitted);
            assert_eq!(e.io().keys().map(|(k, _)| k).collect::<Vec<_>>(), expected);
            assert_eq!(e.io_summary().list_request, requested);
            assert_eq!(
                e.point_list().len(),
                if requested == Some(true) { 2 } else { 0 }
            );
            assert_eq!(e.io().required_inputs().len(), 1);
            let root = persisted(&emitted).inventory.unwrap().settings;
            assert_eq!(root.is_some(), settings.is_some());
            assert_eq!(root.as_ref().and_then(|s| s.generate_pointlist), requested);
            assert_eq!(
                root.as_ref().and_then(|s| s.controlled_device.as_deref()),
                device
            );
        }
    }
}

#[test]
fn unused_and_undriven_subjects_remain_discoverable_only() {
    let mut doc: Value = serde_json::from_slice(include_bytes!(
        "../../oce-cxf/tests/fixtures/minimal_loop.jsonld"
    ))
    .unwrap();
    let nodes = doc["@graph"].as_array_mut().unwrap();
    nodes[0][PROPERTY] = json!(r#"{"generatePointlist":true}"#);
    for (dir, key) in [("Input", "urn:unused"), ("Output", "urn:undriven")] {
        let field = format!("S231:has{dir}");
        let old = nodes[0][&field].take();
        nodes[0][&field] = json!([old, {"@id":key}]);
        nodes.push(json!({"@id":key,"@type":format!("S231:Real{dir}"),
            "S231:isOfDataType":{"@id":"S231:Real"}, "S231:min":-0.0,
            "urn:oce:io":r#"{"hardwired":false}"#}));
    }
    let bytes = serde_json::to_vec(&doc).unwrap();
    let original = load(&bytes);
    let expected = persisted(&bytes).inventory.unwrap();
    doc["@graph"].as_array_mut().unwrap().reverse();
    let permuted = serde_json::to_vec(&doc).unwrap();
    for emitted in [
        permuted,
        original.export_cxf().unwrap().bytes,
        oce_cxf::write_document(&oce_cxf::parse_document(&bytes).unwrap()).unwrap(),
    ] {
        let e = load(&emitted);
        assert_eq!(persisted(&emitted).inventory.as_ref(), Some(&expected));
        let s = e.io_summary();
        assert_eq!(
            (s.declarations, s.required_inputs, s.receipts, s.listed),
            (4, 1, 1, 2)
        );
        assert!(e.get_output("urn:undriven").is_err());
        for key in ["urn:unused", "urn:undriven"] {
            let d = e
                .io()
                .declarations()
                .find(|d| d.source.iri.as_ref() == key)
                .unwrap();
            assert!(!d.listed && !d.roles.connector && !d.roles.required && !d.roles.receipt);
            assert_eq!(d.source.io.unwrap().hardwired, Some(false));
            assert!(!d.source.io.unwrap().requests_hardwiring());
            assert!(d.source.links.is_empty());
            assert_eq!(
                d.roles.domain,
                Some(SignalDomain::Real {
                    min: Some((-0.0f64).to_bits()),
                    max: None
                })
            );
        }
    }
}

#[test]
fn direct_wire_roles_use_exact_domains_and_no_alias() {
    let source = include_bytes!("../../oce-cxf/tests/fixtures/declared_output_attrs.jsonld");
    for (kind, min, max, expected) in [
        (
            "Integer",
            json!(i64::MIN),
            json!(i64::MAX),
            SignalDomain::Integer {
                min: i64::MIN,
                max: i64::MAX,
            },
        ),
        (
            "Integer",
            json!(-9007199254740993i64),
            json!(9007199254740993i64),
            SignalDomain::Integer {
                min: -9007199254740993,
                max: 9007199254740993,
            },
        ),
        (
            "Real",
            json!(-0.0),
            json!(0.25),
            SignalDomain::Real {
                min: Some((-0.0f64).to_bits()),
                max: Some(0.25f64.to_bits()),
            },
        ),
    ] {
        let mut doc: Value = serde_json::from_slice(source).unwrap();
        for n in doc["@graph"].as_array_mut().unwrap() {
            let iri = n["@id"].as_str().unwrap();
            let dir = if iri.ends_with(".uPass") {
                "Input"
            } else if iri.ends_with(".yPass") {
                "Output"
            } else {
                continue;
            };
            n["@type"] = json!(format!("S231:{kind}{dir}"));
            n["S231:isOfDataType"] = json!({"@id":format!("S231:{kind}")});
            for key in ["S231:min", "S231:max", "S231:unit", "S231:quantity"] {
                n.as_object_mut().unwrap().remove(key);
            }
            if dir == "Input" {
                n["S231:min"] = min.clone();
                n["S231:max"] = max.clone();
            }
        }
        let bytes = serde_json::to_vec(&doc).unwrap();
        let e = load(&bytes);
        let inventory = persisted(&bytes).inventory.unwrap();
        for (key, peer) in [(".uPass", ".yPass"), (".yPass", ".uPass")] {
            let row = inventory
                .declarations
                .iter()
                .find(|d| d.key.as_str().ends_with(key))
                .unwrap();
            assert_eq!(row.domain, Some(expected));
            assert_eq!(row.links.len(), 1);
            assert!(row.links[0].as_str().ends_with(peer));
            assert!(row.driver.is_none());
        }
        for engine in [&e, &load(&e.export_cxf().unwrap().bytes)] {
            let mut count = 0;
            for d in engine
                .io()
                .declarations()
                .filter(|d| d.source.iri.ends_with("Pass"))
            {
                count += 1;
                assert!(d.roles.connector && d.roles.driver.is_none());
                assert_eq!(d.roles.required, d.source.direction == Dir::In);
                assert_eq!(d.roles.receipt, d.source.direction == Dir::Out);
                assert_eq!(d.roles.domain, Some(expected));
            }
            assert_eq!(count, 2);
        }
    }
}

#[test]
fn two_alias_requests_do_not_flow_to_the_driver_or_each_other() {
    let raw =
        include_bytes!("../../oce-cxf/tests/fixtures/g36/cooling_only_active_air_flow.jsonld");
    let mut graph: Value = serde_json::from_slice(raw).unwrap();
    let root = "http://example.org#g36.source.cooling_only_active_air_flow";
    let first = format!("{root}.VActMin_flow");
    let second = format!("{root}.VActHeaMax_flow");
    let driver = format!("{root}.actMin.y");
    let baseline = load(raw);
    assert_eq!(baseline.io().list_request(), None);
    assert_eq!(baseline.io().listed().count(), 0);
    assert_eq!(baseline.io().required_inputs().len(), 2);
    for n in graph["@graph"].as_array_mut().unwrap() {
        if n["@id"] == first {
            n[PROPERTY] = json!(r#"{"trend":{"interval":0,"enable":false}}"#);
        }
        if n["@id"] == second {
            n[PROPERTY] = json!(r#"{"trend":{"interval":0.25}}"#);
            n[oce_api::semantic::PROPERTY] = json!(
                r#"[{"language":"V","version":"1","format":"a/b","payload":"first"},{"language":"V","version":"1","format":"a/b","payload":"second"}]"#
            );
        }
        if n.get("S231:containsBlock").is_some() {
            n[PROPERTY] = json!(r#"{"generatePointlist":true}"#);
        }
    }
    let bytes = serde_json::to_vec(&graph).unwrap();
    let original = load(&bytes);
    let dto = oce_cxf::write_document(&oce_cxf::parse_document(&bytes).unwrap()).unwrap();
    for emitted in [dto, original.export_cxf().unwrap().bytes] {
        let e = load(&emitted);
        let inventory = persisted(&emitted).inventory.unwrap();
        assert_eq!(inventory, persisted(&bytes).inventory.unwrap());
        assert_eq!(inventory.settings.unwrap().generate_pointlist, Some(true));
        assert_eq!(e.point_list().len(), 5);
        assert_eq!(e.content_id().unwrap(), baseline.content_id().unwrap());
        assert_eq!(e.io().listed().count(), 5);
        let s = e.io_summary();
        assert_eq!(
            (
                s.declarations,
                s.required_inputs,
                s.receipts,
                s.aliases,
                s.listed
            ),
            (5, 2, 3, 3, 5)
        );
        let role = e.io().roles(&driver).unwrap();
        assert!(role.connector && !role.required && !role.receipt);
        assert_eq!(role.direction, Some(Dir::Out));
        assert!(role.diagnostic_output);
        let sink = e.io().roles(&format!("{root}.actMin.u1")).unwrap();
        assert_eq!(sink.domain, role.domain);
        assert_eq!(sink.direction, Some(Dir::In));
        assert!(!sink.diagnostic_output && !sink.required && !sink.receipt);
        for (id, interval, enable) in [(&first, 0.0f64, Some(false)), (&second, 0.25, None)] {
            let d = e
                .io()
                .listed()
                .find(|d| d.source.iri.as_ref() == id)
                .unwrap();
            assert_eq!(d.roles.driver.as_deref(), Some(driver.as_str()));
            assert!(d.roles.receipt && !d.roles.connector && !d.roles.required);
            let trend = d.source.io.unwrap().trend.unwrap();
            assert_eq!(trend.interval.to_bits(), interval.to_bits());
            assert_eq!(trend.enable, enable);
            assert_eq!(trend.enabled(), id == &second);
            use oce_api::engineering::TrendCadence;
            assert_eq!(
                trend.cadence(),
                if id == &first {
                    TrendCadence::OnChange
                } else {
                    TrendCadence::Periodic(0.25)
                }
            );
            let row = inventory
                .declarations
                .iter()
                .find(|d| d.key.as_str() == id)
                .unwrap();
            assert!(row.listed && row.receipt && !row.required);
            assert_eq!(row.driver.as_ref().unwrap().as_str(), driver);
            assert_eq!(row.settings.unwrap().trend, Some(trend));
            if id == &second {
                assert_eq!(
                    row.records
                        .iter()
                        .map(|r| r.payload.as_str())
                        .collect::<Vec<_>>(),
                    ["first", "second"]
                );
            } else {
                assert!(row.records.is_empty());
            }
        }
    }
}

const ROOT: &str = "urn:open-control-library:bundle:ahu_0023";
const INPUT: &str = "urn:open-control-library:bundle:ahu_0023.Supply_Air_Temperature_Setpoint";
const TARGET: &str = "urn:open-control-library:bundle:ahu_0023.withLow.u2";
const OWNER: &str = "urn:open-control-library:bundle:ahu_0023.withLow";

fn original_edge(doc: &Value) -> bool {
    let nodes = doc["@graph"].as_array().unwrap();
    let node = |id: &str| nodes.iter().find(|n| n["@id"] == id);
    node(ROOT).is_some_and(|n| {
        n["S231:hasInput"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["@id"] == INPUT)
    }) && node(OWNER).is_some_and(|n| n["S231:hasInput"][1]["@id"] == TARGET)
        && node(TARGET).is_some()
        && node(INPUT).is_some_and(|n| {
            n["S231:isConnectedTo"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["@id"] == TARGET)
        })
}

#[test]
#[ignore = "supply OCE_AHU_GRAPH from open-control-library faults/ahu/AHU-0023/graph.cxf.jsonld"]
fn ahu_inventory_and_expanded_edge_survive_both_exchange_routes() {
    let raw = std::fs::read(std::env::var_os("OCE_AHU_GRAPH").unwrap()).unwrap();
    let mut doc: Value = serde_json::from_slice(&raw).unwrap();
    for enabled in [false, true] {
        if enabled {
            let root = doc["@graph"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|n| n["@id"] == ROOT)
                .unwrap();
            root[PROPERTY] = json!(r#"{"generatePointlist":true}"#);
        }
        let bytes = serde_json::to_vec(&doc).unwrap();
        let e = load(&bytes);
        let dto = oce_cxf::write_document(&oce_cxf::parse_document(&bytes).unwrap()).unwrap();
        for (route, emitted) in [dto, e.export_cxf().unwrap().bytes].into_iter().enumerate() {
            let parsed: Value = serde_json::from_slice(&emitted).unwrap();
            assert!(original_edge(&parsed));
            for (id, new) in [(ROOT, "urn:changed"), (TARGET, "urn:reminted.u2")] {
                let changed = String::from_utf8(emitted.clone())
                    .unwrap()
                    .replace(&format!("\"{id}\""), &format!("\"{new}\""));
                assert!(!original_edge(&serde_json::from_str(&changed).unwrap()));
                let emit = |bytes: &[u8]| {
                    let engine = load(bytes);
                    assert_eq!(engine.content_id().unwrap(), e.content_id().unwrap());
                    if route == 0 {
                        oce_cxf::write_document(&oce_cxf::parse_document(bytes).unwrap()).unwrap()
                    } else {
                        engine.export_cxf().unwrap().bytes
                    }
                };
                let fixed = emit(changed.as_bytes());
                assert_eq!(fixed, emit(&fixed));
                assert!(!original_edge(&serde_json::from_slice(&fixed).unwrap()));
            }
            let again = load(&emitted);
            let model = persisted(&emitted);
            let inventory = model.inventory.unwrap();
            assert_eq!(inventory.root.as_str(), ROOT);
            let row = inventory
                .declarations
                .iter()
                .find(|d| d.key.as_str() == INPUT)
                .unwrap();
            assert_eq!(row.links.len(), 4);
            assert!(row.links.iter().any(|key| key.as_str() == TARGET));
            let point = model
                .points
                .iter()
                .find(|p| p.key.as_str() == INPUT)
                .unwrap();
            assert_eq!(point.endpoints.len(), 4);
            assert!(point.endpoints.iter().any(|e| e.iri.as_ref() == TARGET
                && e.owner.as_ref() == OWNER
                && e.port == 1
                && e.direction == Dir::In));
            let s = again.io_summary();
            assert_eq!(
                (
                    s.total,
                    s.analog_inputs,
                    s.digital_inputs,
                    s.analog_outputs,
                    s.digital_outputs
                ),
                (69, 30, 11, 18, 10)
            );
            let io = again.io();
            assert_eq!(io.required_inputs().len(), 3);
            assert_eq!(io.declarations().filter(|d| d.roles.receipt).count(), 2);
            assert_eq!(io.listed().count(), if enabled { 5 } else { 0 });
            let input = io
                .declarations()
                .find(|d| d.source.iri.as_ref() == INPUT)
                .unwrap();
            assert_eq!(input.source.links.len(), 4);
            let source = again.semantic_interface().unwrap();
            assert_eq!(source.root.as_ref(), ROOT);
            assert!(input.source.links.iter().any(|id| {
                source.endpoints[id.0 as usize].as_ref().is_some_and(|e| {
                    e.iri.as_ref() == TARGET
                        && e.owner.as_ref() == OWNER
                        && e.port == 1
                        && e.direction == Dir::In
                })
            }));
            for (alias, driver) in [("yDayOk", "evaluable.y"), ("yFault", "fault.y")] {
                assert_eq!(
                    io.roles(&format!("{ROOT}.{alias}"))
                        .unwrap()
                        .driver
                        .as_deref(),
                    Some(format!("{ROOT}.{driver}").as_str())
                );
            }
        }
    }
}
