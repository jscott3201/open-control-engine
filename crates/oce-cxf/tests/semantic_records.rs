//! Hand-listed identities and bytes, independent of both CXF writers.
use oce_cxf::{
    CxfError, ResolveOptions, export, export_with_report, import_cxf, parse_document,
    write_document,
};
use oce_diag::DiagCode;
use oce_model::{Dir, ModelGraph};
use serde_json::{Value, json};

const KEY: &str = "urn:oce:semantic-records";
const ARRAY: &str = r#"[{"payload":"A\r\n\t\u0000\u007f\u0085e\u0301é\ud83c\udf21\\\"","format":"text/Plain","version":"01","language":"vEndor"},{"language":"Brick","version":"1.5","format":"text/turtle","payload":"@context https://example.org "},{"language":"Brick","version":"1.5","format":"text/turtle","payload":"@context https://example.org "}]"#;
const CANONICAL: &str = r#"[{"language":"vEndor","version":"01","format":"text/Plain","payload":"A\u000d\u000a\u0009\u0000\u007f\u0085éé🌡\\\""},{"language":"Brick","version":"1.5","format":"text/turtle","payload":"@context https://example.org "},{"language":"Brick","version":"1.5","format":"text/turtle","payload":"@context https://example.org "}]"#;
fn graph() -> Value {
    json!({"@context":{"S231":"http://data.ashrae.org/S231#","m":"urn:site:Plant."},"@graph":[
        {"@id":"m:M","@type":"S231:Block","S231:containsBlock":{"@id":"m:M.add"},
        "S231:hasInput":[{"@id":"m:M.u"},{"@id":"m:M.unused"}],
        "S231:hasOutput":[{"@id":"m:M.y"},{"@id":"m:M.alias"},{"@id":"m:M.wire"},{"@id":"m:M.undriven"}]},
        {"@id":"m:M.add","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Add",
         "S231:hasInput":[{"@id":"m:M.add.u2"},{"@id":"m:M.add.u1"}],"S231:hasOutput":{"@id":"m:M.add.y"}},
        {"@id":"m:M.add.u2","@type":"S231:RealInput"},
        {"@id":"m:M.add.u1","@type":"S231:RealInput"},
        {"@id":"m:M.add.y","@type":"S231:RealOutput","S231:isConnectedTo":[{"@id":"m:M.y"},{"@id":"m:M.alias"}]},
        {"@id":"m:M.u","@type":"S231:RealInput","S231:isConnectedTo":[{"@id":"m:M.add.u2"},{"@id":"m:M.add.u1"},{"@id":"m:M.wire"}],(KEY):ARRAY},
        {"@id":"m:M.unused","@type":"S231:RealInput",(KEY):ARRAY},
        {"@id":"m:M.y","@type":"S231:RealOutput",(KEY):ARRAY},
        {"@id":"m:M.alias","@type":"S231:RealOutput",(KEY):"[]"},
        {"@id":"m:M.wire","@type":"S231:RealOutput",(KEY):ARRAY},
        {"@id":"m:M.undriven","@type":"S231:RealOutput",(KEY):ARRAY}
    ]})
}
fn load(bytes: &[u8]) -> ModelGraph {
    import_cxf(bytes, &ResolveOptions::default()).unwrap().0
}

#[test]
fn engineering_settings_keep_each_alias_and_unlinked_subject_independent() {
    const IO: &str = "urn:oce:io";
    let mut doc = graph();
    let cases = [
        (0, r#"{"generatePointlist":false,"controlledDevice":"AHU"}"#),
        (5, r#"{"physical":"sensor","hardwired":false}"#),
        (6, r#"{"hardwired":true}"#),
        (7, r#"{"trend":{"interval":0,"enable":false}}"#),
        (8, r#"{"trend":{"interval":0.125}}"#),
        (10, r#"{"physical":"actuator"}"#),
    ];
    for (i, s) in cases {
        doc["@graph"][i][IO] = json!(s);
    }
    doc["@graph"][8][IO] = json!(r#"{ "trend": { "interval":125e-3 } }"#);
    doc["@graph"][5][IO] = json!(r#"{"hardwired":false,"physical":"sensor"}"#);
    let raw = serde_json::to_vec(&doc).unwrap();
    let m = load(&raw);
    let dto = |bytes: &[u8]| write_document(&parse_document(bytes).unwrap()).unwrap();
    for (i, bytes) in [
        dto(&raw),
        export(&m).unwrap(),
        export_with_report(&m).unwrap().bytes,
    ]
    .into_iter()
    .enumerate()
    {
        let actual: Value = serde_json::from_slice(&bytes).unwrap();
        let nodes = actual["@graph"].as_array().unwrap();
        assert_eq!(
            nodes.iter().filter(|n| n.get(IO).is_some()).count(),
            cases.len()
        );
        for (index, text) in cases {
            let id = doc["@graph"][index]["@id"].as_str().unwrap();
            let id = if i == 0 {
                id.to_owned()
            } else {
                id.replace("m:", "urn:site:Plant.")
            };
            assert_eq!(nodes.iter().find(|n| n["@id"] == id).unwrap()[IO], text);
        }
        let reloaded = load(&bytes);
        oracle(&reloaded, "urn:site:");
        assert_eq!(
            bytes,
            if i == 0 {
                dto(&bytes)
            } else {
                export(&reloaded).unwrap()
            }
        );
    }
}

#[test]
fn engineering_profiles_reject_misplacement_aliases_and_conflicts() {
    const IO: &str = "urn:oce:io";
    for (i, s, code) in [
        (0, r#"{"physical":"sensor"}"#, DiagCode::IoPlacement),
        (2, r#"{"hardwired":false}"#, DiagCode::IoPlacement),
        (
            5,
            r#"{"hardwired":false,"\u0068ardwired":false}"#,
            DiagCode::IoDuplicate,
        ),
        (5, r#"{"trend":{"enable":true}}"#, DiagCode::IoShape),
        (
            5,
            r#"{"physical":"software","hardwired":true}"#,
            DiagCode::IoConflict,
        ),
        (7, r#"{"physical":"sensor"}"#, DiagCode::IoConflict),
        (
            7,
            r#"{"trend":{"interval":4294967295.000000001}}"#,
            DiagCode::IoValue,
        ),
    ] {
        let mut v = graph();
        v["@graph"][i][IO] = json!(s);
        refusal(&v, code);
    }
    let mut v = graph();
    v["@context"]["p"] = json!("urn:oce:");
    v["@graph"][5]["p:io"] = json!(r#"{"hardwired":true}"#);
    refusal(&v, DiagCode::IoPlacement);
    let mut v = graph();
    v["@graph"][0]["S231:generatePointlist"] = json!(true);
    refusal(&v, DiagCode::IoPlacement);
    let mut v = graph();
    v["@graph"][0]["S231:hasInput"][0][IO] = json!(r#"{"hardwired":true}"#);
    refusal(&v, DiagCode::IoPlacement);
}

#[path = "engineering_limits.rs"]
mod engineering_limits;

fn oracle(model: &ModelGraph, ns: &str) {
    let i = model.interface.as_ref().unwrap();
    assert_eq!(&*i.root, format!("{ns}Plant.M"));
    assert_eq!(i.declarations.len(), 6);
    for (d, (suffix, dir, n)) in i.declarations.iter().zip([
        ("u", Dir::In, 3),
        ("unused", Dir::In, 0),
        ("alias", Dir::Out, 1),
        ("undriven", Dir::Out, 0),
        ("wire", Dir::Out, 1),
        ("y", Dir::Out, 1),
    ]) {
        assert_eq!(d.direction, dir);
        assert_eq!(&*d.iri, format!("{ns}Plant.M.{suffix}"));
        assert_eq!(d.links.len(), n);
        if suffix == "alias" {
            assert!(d.records.is_empty());
            continue;
        }
        assert_eq!(d.records.len(), 3);
        assert_eq!(
            d.records[0].payload.as_bytes(),
            "A\r\n\t\0\u{7f}\u{85}e\u{301}é🌡\\\"".as_bytes()
        );
        assert_eq!(d.records[1], d.records[2]);
        assert!(d.projection.is_empty());
    }
    assert_eq!(i.declarations[2].links, i.declarations[5].links);
    let add = model
        .blocks
        .iter()
        .find(|b| b.instance_iri.as_deref() == Some(&format!("{ns}Plant.M.add")))
        .unwrap();
    let wire = model.blocks.iter().find(|b| b.id != add.id).unwrap();
    assert_eq!(
        i.declarations[0].links,
        [add.inputs[0], add.inputs[1], wire.inputs[0]]
    );
    assert_eq!(i.declarations[4].links, [wire.outputs[0]]);
    assert_eq!(i.declarations[5].links, [add.outputs[0]]);
    let driver = i.endpoints[add.outputs[0].0 as usize].as_ref().unwrap();
    assert_eq!(&*driver.iri, format!("{ns}Plant.M.add.y"));
    assert_eq!((driver.direction, driver.port), (Dir::Out, 0));
    for id in [wire.inputs[0], wire.outputs[0]] {
        assert!(i.endpoints.get(id.0 as usize).is_none_or(Option::is_none));
    }
    for (k, id) in add.inputs.iter().enumerate() {
        let e = i.endpoints[id.0 as usize].as_ref().unwrap();
        assert_eq!(&*e.owner, format!("{ns}Plant.M.add"));
        assert_eq!(&*e.iri, format!("{ns}Plant.M.add.u{}", k + 1));
        assert_eq!((e.direction, e.port), (Dir::In, k));
    }
}

#[test]
fn expanded_identity_and_canonical_bytes_survive_both_writers() {
    for ns in ["urn:site:", "https://other.example.org#"] {
        for reverse in [false, true] {
            let mut doc = graph();
            doc["@context"]["m"] = json!(format!("{ns}Plant."));
            if reverse {
                doc["@graph"].as_array_mut().unwrap().reverse()
            }
            let raw = serde_json::to_vec(&doc).unwrap();
            let m = load(&raw);
            oracle(&m, ns);
            let dto = |bytes: &[u8]| write_document(&parse_document(bytes).unwrap()).unwrap();
            for (index, bytes) in [dto(&raw), export(&m).unwrap()].into_iter().enumerate() {
                let reloaded = load(&bytes);
                oracle(&reloaded, ns);
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                let records: Vec<_> = value["@graph"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|n| n.get(KEY))
                    .collect();
                assert_eq!(records, vec![&json!(CANONICAL); 5]);
                assert_eq!(
                    bytes,
                    if index == 0 {
                        dto(&bytes)
                    } else {
                        export(&reloaded).unwrap()
                    }
                );
            }
        }
    }
}

fn refusal(v: &Value, code: DiagCode) {
    let raw = serde_json::to_vec(v).unwrap();
    for err in [
        import_cxf(&raw, &ResolveOptions::default()).unwrap_err(),
        parse_document(&raw)
            .and_then(|doc| write_document(&doc))
            .unwrap_err(),
    ] {
        let CxfError::Validation { diagnostics: d, .. } = err else {
            panic!("{err:?}")
        };
        assert_eq!(d[0].code, code, "{d:?}");
    }
}

#[test]
fn literal_key_placement_context_and_budget_are_checked_before_normalization() {
    let mut array = graph();
    array["@graph"][5]["S231:isArray"] = json!(true);
    refusal(&array, DiagCode::SemanticPlacement);
    let mut duplicate = graph();
    duplicate["@graph"][0]["S231:hasInput"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:site:Plant.M.u"}));
    refusal(&duplicate, DiagCode::SemanticPlacement);
    for idx in [0, 1, 2, 4] {
        let mut v = graph();
        v["@graph"][idx][KEY] = json!(ARRAY);
        refusal(&v, DiagCode::SemanticPlacement);
        v["@graph"][idx][KEY] = json!("not an array");
        refusal(&v, DiagCode::SemanticPlacement);
    }
    let mut v = graph();
    v["@graph"][1]["unread"] = json!({(KEY):ARRAY});
    refusal(&v, DiagCode::SemanticPlacement);
    let mut v = graph();
    v["@context"]["alias"] = json!(KEY);
    refusal(&v, DiagCode::SemanticPlacement);
    let mut v = graph();
    v["@context"]["m"] = json!("https://site.example/Plant.");
    v["@context"]["urn"] = json!("https://example.org#");
    refusal(&v, DiagCode::SemanticPlacement);
    let mut v = graph();
    v["@context"]["p"] = json!("urn:oce:");
    v["@graph"][5]["p:semantic-records"] = json!("[]");
    refusal(&v, DiagCode::SemanticPlacement);
    let mut v = graph();
    v["@graph"][5][KEY] = Value::Null;
    refusal(&v, DiagCode::SemanticShape);
    v["@graph"][5][KEY] = json!(r#"[{"language":"V","langu\u0061ge":"x"}]"#);
    refusal(&v, DiagCode::SemanticDuplicate);
    v["@graph"][5][KEY] = json!(format!("[]{}", " ".repeat(524286)));
    load(&serde_json::to_vec(&v).unwrap());
    v["@graph"][5][KEY] = json!(format!("[]{}", " ".repeat(524287)));
    refusal(&v, DiagCode::ResourceLimitExceeded);
}

#[test]
fn output_context_must_not_rebind_an_absolute_scheme() {
    let mut doc = graph();
    doc["@context"] = json!({"m":"urn:site:Plant."});
    let full = doc
        .to_string()
        .replace("S231:", "http://data.ashrae.org/S231#");
    for name in [
        "M", "M.u", "M.add", "M.add.u2", "M.add.y", "M.wire", "M.unused",
    ] {
        let raw = full.replace(&format!("\"m:{name}\""), &format!("\"S231:Plant.{name}\""));
        let model = load(raw.as_bytes());
        let dto = write_document(&parse_document(raw.as_bytes()).unwrap()).unwrap();
        assert!(
            std::str::from_utf8(&dto)
                .unwrap()
                .contains(&format!("\"S231:Plant.{name}\""))
        );
        for result in [export(&model), export_with_report(&model).map(|r| r.bytes)] {
            assert!(
                matches!(result,Err(CxfError::Validation { diagnostics: ref d, .. }) if d[0].code==DiagCode::IoIdentityLoss),
                "{name}: {result:?}"
            );
        }
    }
    let safe = full.replace("urn:site:Plant.", "S231://site/Plant.");
    let bytes = export(&load(safe.as_bytes())).unwrap();
    oracle(&load(&bytes), "S231://site/");
}

#[test]
fn source_limit_applies_even_when_canonical_records_shrink() {
    let mut source = graph();
    source["@graph"][5][KEY] = json!(format!("[{}]", " ".repeat(1024)));
    let mut doc = parse_document(&serde_json::to_vec(&source).unwrap()).unwrap();
    doc.other.insert("padding", oce_cxf::JsonText::string(""));
    let cap = 8 << 20;
    let padding = cap - serde_json::to_vec(&doc).unwrap().len();
    for extra in [1, 0] {
        doc.other.insert(
            "padding",
            oce_cxf::JsonText::string(&"x".repeat(padding + extra)),
        );
        assert_eq!(serde_json::to_vec(&doc).unwrap().len(), cap + extra);
        let result = write_document(&doc);
        if extra == 0 {
            assert!(result.unwrap().len() < cap);
        } else {
            assert!(
                matches!(result,Err(CxfError::Validation { diagnostics: d, .. }) if d[0].code==DiagCode::ResourceLimitExceeded && d[0].message.contains("source spelling"))
            );
        }
    }
}

#[test]
fn canonical_expansion_admits_exactly_eight_mib_and_refuses_one_more_byte() {
    let mut source = graph();
    let rows = json!([{"language":"V","version":"1","format":"a/b","payload":"\n".repeat(128)}]);
    source["@graph"][5][KEY] = json!(rows.to_string());
    let mut doc = parse_document(&serde_json::to_vec(&source).unwrap()).unwrap();
    doc.other.insert("padding", oce_cxf::JsonText::string(""));
    let length = write_document(&doc).unwrap().len();
    let cap = 8 * 1024 * 1024;
    for extra in [0, 1] {
        doc.other.insert(
            "padding",
            oce_cxf::JsonText::string(&"x".repeat(cap - length + extra)),
        );
        assert!(serde_json::to_vec(&doc).unwrap().len() < cap);
        let bytes = write_document(&doc);
        if extra == 0 {
            assert_eq!(bytes.unwrap().len(), cap)
        } else {
            assert!(
                matches!(bytes,Err(CxfError::Validation { diagnostics: d, .. }) if d[0].code==DiagCode::ResourceLimitExceeded)
            )
        }
    }
}

#[test]
fn only_annotated_exports_require_the_registry_to_admit_the_result() {
    let mut source = graph();
    let mut annotated = load(&serde_json::to_vec(&source).unwrap());
    for node in source["@graph"].as_array_mut().unwrap() {
        node.as_object_mut().unwrap().remove(KEY);
    }
    let mut plain = load(&serde_json::to_vec(&source).unwrap());
    for model in [&mut annotated, &mut plain] {
        let block = model
            .blocks
            .iter_mut()
            .find(|b| b.class_iri.as_ref() == "CDL.Reals.Add")
            .unwrap();
        block.class_iri = "CDL.Reals.Unknown".into();
    }
    let bytes = export(&plain).unwrap();
    assert_eq!(bytes, export_with_report(&plain).unwrap().bytes);
    for err in [
        import_cxf(&bytes, &ResolveOptions::default()).unwrap_err(),
        export(&annotated).unwrap_err(),
        export_with_report(&annotated).unwrap_err(),
    ] {
        assert!(
            matches!(err,CxfError::Validation { diagnostics: ref d, .. } if d.iter().any(|e|e.code==DiagCode::ClassNotFound)),
            "{err:?}"
        );
    }
}

#[test]
fn shuffled_failures_choose_the_same_expanded_subject_and_ordinal() {
    let mut v = graph();
    let mut model = load(&serde_json::to_vec(&v).unwrap());
    let interface = std::sync::Arc::make_mut(model.interface.as_mut().unwrap());
    for index in [0, 1, 5] {
        interface.declarations[index].records[1].payload.clear();
    }
    for idx in [5, 6, 7] {
        v["@graph"][idx][KEY] = json!(
            r#"[{"language":"V","version":"1","format":"a/b","payload":"ok"},{"language":"V","version":"1","format":"a/b","payload":""}]"#
        );
    }
    for _ in 0..2 {
        let raw = serde_json::to_vec(&v).unwrap();
        for err in [
            import_cxf(&raw, &ResolveOptions::default()).unwrap_err(),
            write_document(&parse_document(&raw).unwrap()).unwrap_err(),
            export(&model).unwrap_err(),
            export_with_report(&model).unwrap_err(),
        ] {
            let CxfError::Validation { diagnostics: d, .. } = err else {
                panic!("{err:?}")
            };
            assert_eq!(d.len(), 1);
            assert_eq!(d[0].code, DiagCode::SemanticShape);
            assert_eq!(d[0].subject.as_deref(), Some("urn:site:Plant.M.u"));
            assert!(d[0].message.contains("record 1, field payload"));
        }
        v["@graph"].as_array_mut().unwrap().reverse();
        std::sync::Arc::make_mut(model.interface.as_mut().unwrap())
            .declarations
            .reverse();
    }
}

#[test]
fn verification_names_the_first_stale_link_even_after_reordering() {
    let mut model = load(&serde_json::to_vec(&graph()).unwrap());
    // Valid, surviving connector IDs let both rows through planning. Only
    // checking their actual targets and drivers can detect these edits.
    let rows = &mut std::sync::Arc::make_mut(model.interface.as_mut().unwrap()).declarations;
    let wrong_driver = rows[0].links[0];
    rows[2].links[0] = wrong_driver;
    rows[5].links[0] = wrong_driver;
    for expected in ["urn:site:Plant.M.alias", "urn:site:Plant.M.u"] {
        if expected == "urn:site:Plant.M.u" {
            std::sync::Arc::make_mut(model.interface.as_mut().unwrap()).declarations[0]
                .links
                .pop();
        }
        for _ in 0..2 {
            for err in [
                export(&model).unwrap_err(),
                export_with_report(&model).unwrap_err(),
            ] {
                assert!(
                    matches!(err,CxfError::Validation { diagnostics: ref d, .. } if d.len()==1 && d[0].code==DiagCode::IoIdentityLoss && d[0].subject.as_deref()==Some(expected)),
                    "{err:?}"
                );
            }
            std::sync::Arc::make_mut(model.interface.as_mut().unwrap())
                .declarations
                .reverse();
        }
    }
}

#[test]
fn partial_deferral_distinguishes_structural_errors_and_annotated_loss() {
    let mut doc: Value =
        serde_json::from_str(include_str!("fixtures/enum_deferral_miniature.jsonld")).unwrap();
    for annotated in [false, true] {
        if annotated {
            let input = doc["@graph"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|n| n["@id"] == "http://example.org#Mini.bIn")
                .unwrap();
            input[KEY] = json!(ARRAY);
        }
        let mut model = load(&serde_json::to_vec(&doc).unwrap());
        for duplicate in [false, true] {
            if duplicate {
                model.boundary_inputs.push(model.boundary_inputs[0].clone());
            }
            let (code, subject) = if annotated {
                (DiagCode::IoIdentityLoss, "http://example.org#Mini.bIn")
            } else if duplicate {
                (DiagCode::ExportUnsupported, "http://example.org#Mini.bIn")
            } else {
                (DiagCode::IoIdentityLoss, "http://example.org#Mini.con.u_s")
            };
            for err in [
                export(&model).unwrap_err(),
                export_with_report(&model).unwrap_err(),
            ] {
                let CxfError::Validation { diagnostics: d, .. } = err else {
                    panic!("{err:?}")
                };
                let errors: Vec<_> = d
                    .iter()
                    .filter(|e| e.severity == oce_diag::Severity::Error)
                    .collect();
                assert_eq!(errors.len(), 1, "{d:?}");
                assert_eq!(errors[0].code, code);
                assert_eq!(errors[0].subject.as_deref(), Some(subject));
            }
        }
    }
}

#[test]
fn total_deferral_distinguishes_captured_endpoints_from_flat_graphs() {
    // Keep just the PID. Its enum parameter defers the entire model, without
    // any engineering or semantic annotation on the imported interface.
    let mut doc: Value =
        serde_json::from_str(include_str!("fixtures/enum_deferral_miniature.jsonld")).unwrap();
    let nodes = doc["@graph"].as_array_mut().unwrap();
    nodes.retain(|node| {
        let id = node["@id"].as_str().unwrap();
        !["Mini.cons", "Mini.src", "Mini.gain"]
            .iter()
            .any(|name| id.contains(name))
    });
    nodes[0]["S231:containsBlock"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    for node in nodes {
        match node["@id"].as_str().unwrap() {
            "http://example.org#Mini.con.y" => {
                node["S231:isConnectedTo"] = json!({"@id":"http://example.org#Mini.yOut"});
            }
            "http://example.org#Mini.bIn" => {
                node["S231:isConnectedTo"] = json!([
                    {"@id":"http://example.org#Mini.con.u_s"},
                    {"@id":"http://example.org#Mini.con.u_m"}
                ]);
            }
            _ => (),
        }
    }
    let mut model = load(&serde_json::to_vec(&doc).unwrap());
    assert_eq!(model.blocks.len(), 1);
    for err in [
        export(&model).unwrap_err(),
        export_with_report(&model).unwrap_err(),
    ] {
        let CxfError::Validation { diagnostics: d, .. } = err else {
            panic!("{err:?}")
        };
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].code, DiagCode::IoIdentityLoss);
        assert_eq!(
            d[0].subject.as_deref(),
            Some("http://example.org#Mini.con.u_s")
        );
    }
    model.interface = None;
    for err in [
        export(&model).unwrap_err(),
        export_with_report(&model).unwrap_err(),
    ] {
        let CxfError::Validation { diagnostics: d, .. } = err else {
            panic!("{err:?}")
        };
        assert!(d.iter().any(|e| e.code == DiagCode::ExportDeferred));
        assert!(d.iter().any(|e| e.code == DiagCode::ExportUnsupported));
        assert!(!d.iter().any(|e| e.code == DiagCode::IoIdentityLoss));
    }
}

#[test]
fn lost_targets_and_deferred_annotations_refuse_atomically() {
    let mut v: Value =
        serde_json::from_str(include_str!("fixtures/enum_deferral_miniature.jsonld")).unwrap();
    let mut output = v.clone();
    for n in output["@graph"].as_array_mut().unwrap() {
        match n["@id"].as_str().unwrap() {
            "http://example.org#Mini.gain.y" => {
                n.as_object_mut().unwrap().remove("S231:isConnectedTo");
            }
            "http://example.org#Mini.cons.y" => {
                n["S231:isConnectedTo"] = json!({"@id":"http://example.org#Mini.yOut"})
            }
            "http://example.org#Mini.yOut" => n[KEY] = json!(ARRAY),
            _ => (),
        }
    }
    let deferred_output = load(&serde_json::to_vec(&output).unwrap());
    for n in v["@graph"].as_array_mut().unwrap() {
        if n["@id"] == "http://example.org#Mini.bIn" {
            n[KEY] = json!(ARRAY)
        }
    }
    let deferred = load(&serde_json::to_vec(&v).unwrap());
    let mut stale = load(&serde_json::to_vec(&graph()).unwrap());
    stale.blocks[0].inputs.swap(0, 1);
    let mut missing = load(&serde_json::to_vec(&graph()).unwrap());
    std::sync::Arc::make_mut(missing.interface.as_mut().unwrap()).endpoints[0] = None;
    let mut renamed = load(&serde_json::to_vec(&graph()).unwrap());
    renamed.blocks[0].instance_iri = Some("urn:site:Plant.M.renamed".into());
    for g in [deferred, deferred_output, stale, missing, renamed] {
        for e in [export(&g).unwrap_err(), export_with_report(&g).unwrap_err()] {
            assert!(
                matches!(e,CxfError::Validation { diagnostics: ref d, .. } if d[0].code==DiagCode::IoIdentityLoss),
                "{e:?}"
            );
        }
    }
}
