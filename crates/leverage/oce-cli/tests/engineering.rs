//! Binary acceptance examples and independent inventory oracles for points and doc.
#[path = "engineering/evidence.rs"]
mod evidence;
#[path = "engineering/limits.rs"]
mod limits;
mod support;
use serde_json::{Value, json};
use support::{case, case_in, oce, oce_in, scratch};

const GUIDE: &str = include_str!("../engineering.md");
const ID: &str = "oce:canon1:437914f6df3f2a207e308f9184f50b4d779e951d627b683f5963fd0f6159a645";
const STAGE: &str = "tests/fixtures/inputs/stage_zero_hold.oce";

fn fence(lang: &str) -> &'static str {
    GUIDE
        .split_once(&format!("```{lang}\n"))
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
}
fn gain() -> Value {
    serde_json::from_str(fence("json")).unwrap()
}
fn report(args: &[&str], doc: &Value) -> Value {
    let mut args = args.to_vec();
    args.extend(["--json", "--from", "cxf", "-"]);
    let run = oce(&args, &serde_json::to_vec(doc).unwrap());
    assert_eq!(run.code, 0, "{}", run.stdout_text());
    assert!(run.stderr.is_empty());
    run.report()
}
fn row<'a>(rows: &'a Value, path: &str) -> &'a Value {
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"] == path)
        .unwrap()
}

#[test]
fn explicit_quantities_reach_check_and_connector_rows_without_changing_list_selection() {
    let mut doc = gain();
    doc["@graph"][5]["http://qudt.org/schema/qudt/hasQuantityKind"] =
        json!({"@id":"http://qudt.org/vocab/quantitykind/Pressure"});
    doc["@graph"][5]["http://qudt.org/schema/qudt#isDeltaQuantity"] = json!(true);
    doc["@graph"][6]["S231:hasQuantityKind"] = json!("CustomQuantity");
    let mut engine = oce_api::Engine::new();
    let _ = engine.load_cxf(&serde_json::to_vec(&doc).unwrap()).unwrap();
    let id = engine.content_id().unwrap().to_string();
    assert_ne!(id, ID);
    let export = engine.export_cxf().unwrap();
    export.complete().unwrap();
    for d in [doc, serde_json::from_slice(&export.bytes).unwrap()] {
        let check = oce(
            &["check", "--from", "cxf", "-"],
            &serde_json::to_vec(&d).unwrap(),
        );
        assert_eq!(check.code, 0);
        let r = check.report();
        assert_eq!(r["content_id"], id);
        assert_eq!(r["inputs"][0]["quantity"], "PressureDifference");
        assert_eq!(r["outputs"][0]["quantity"], "CustomQuantity");
        for args in [&["points"][..], &["points", "--all"], &["doc"]] {
            let r = report(args, &d);
            assert_eq!(r["content_id"], id);
            assert_eq!(r["counts"]["listed"], 2);
            if args[0] == "points" {
                assert_eq!(r["points"], report(args, &gain())["points"]);
            }
            if args.len() > 1 || args[0] == "doc" {
                assert_eq!(
                    row(&r["connectors"], "urn:gain.u")["quantity"],
                    "PressureDifference"
                );
                assert_eq!(
                    row(&r["connectors"], "urn:gain.g.y")["quantity"],
                    "CustomQuantity"
                );
            }
        }
    }
}

#[test]
fn guide_runs_verbatim_and_pins_the_facade_id_and_both_streams() {
    let dir = scratch("engineering_guide");
    let bytes = fence("json").as_bytes();
    std::fs::write(dir.join("gain.jsonld"), bytes).unwrap();
    let mut e = oce_api::Engine::new();
    let _ = e.load_cxf(bytes).unwrap();
    assert_eq!(e.content_id().unwrap().to_string(), ID);
    assert!(GUIDE.contains(ID));
    let names = [
        "id_gain",
        "points_gain",
        "points_gain_json",
        "points_all_gain",
        "points_all_gain_json",
        "doc_gain",
        "doc_gain_json",
        "doc_stdin_gain",
    ];
    let commands = fence("sh");
    assert_eq!(commands.lines().count(), names.len());
    for (line, name) in commands.lines().zip(names) {
        let args = line.strip_prefix("oce ").unwrap();
        if let Some(command) = args.strip_suffix(" < gain.jsonld") {
            case(
                name,
                0,
                &command.split_whitespace().collect::<Vec<_>>(),
                bytes,
            );
        } else {
            case_in(&dir, name, 0, &args.split_whitespace().collect::<Vec<_>>());
        }
    }
    let id = oce_in(&dir, &["id", "gain.jsonld"], b"");
    assert_eq!(id.stdout_text(), format!("{ID}\n"));
    assert!(
        oce_in(&dir, &["points", "gain.jsonld"], b"")
            .stdout_text()
            .starts_with(fence("text"))
    );
    let doc = report(&["doc"], &gain());
    assert_eq!(doc["content_id"], ID);
    let d = &doc["declarations"][0];
    assert_eq!(
        d["settings"]["trend"],
        json!({"cadence":"periodic","enable":null,"enabled":true,"interval_seconds":{"bits":"3fd0000000000000","value":0.25}})
    );
    assert_eq!(d["settings"]["hardwired"], false);
    assert_eq!(d["evidence"]["fields"]["label"]["effective_ordinal"], 1);
    assert_eq!(
        d["links"][0]["vocabulary"]["connector"]["description"],
        "Input to be multiplied with gain"
    );
    let mut permuted = gain();
    permuted["@graph"].as_array_mut().unwrap().reverse();
    for args in [&["doc"][..], &["points"], &["points", "--all"]] {
        assert_eq!(report(args, &permuted), report(args, &gain()));
    }
}

#[test]
fn validation_usage_namespace_and_warning_transcripts() {
    case("help_points", 0, &["points", "--help"], b"");
    case("help_doc", 0, &["doc", "--help"], b"");
    case("doc_usage", 2, &["doc", "--all", "-"], b"");
    case("points_missing_form", 2, &["points", "-"], b"");
    case(
        "doc_namespace",
        2,
        &["doc", "--namespace", "urn:x:", "gain.jsonld"],
        b"",
    );
    case(
        "points_findings",
        1,
        &["points", "tests/fixtures/inputs/unused_input.oce"],
        b"",
    );
    case(
        "doc_parse",
        2,
        &["doc", "--from", "text", "-"],
        b"no sequence",
    );
    case(
        "doc_load",
        2,
        &["--render", "always", "doc", "--from", "cxf", "-"],
        b"{}",
    );
    case("points_warning", 0, &["points", STAGE], b"");
    case(
        "points_wire",
        0,
        &[
            "points",
            "--json",
            "../oce-author/tests/fixtures/wire/econ_enable.json",
        ],
        b"",
    );
    let doc = oce(&["doc", "--json", STAGE], b"").report();
    assert_eq!(doc["stages"], json!(["author", "engine"]));
    assert_eq!(
        doc["load_warnings"],
        json!(["stage-zero-hold", "stage-zero-hold"])
    );
    assert_eq!(doc["findings"].as_array().unwrap().len(), 2);
    for d in doc["declarations"].as_array().unwrap() {
        for link in d["links"].as_array().unwrap() {
            let v = &link["vocabulary"];
            assert_eq!(v["class"], "CDL.Integers.Stage");
            assert_eq!(v["class_notes"], json!([]));
            assert_eq!(v["connector"]["notes"], json!([]));
            assert_eq!(v["connector"]["origin"], "generated");
        }
    }
    let changed = oce(&["doc", "--json", STAGE, "--namespace", "urn:other:"], b"").report();
    assert_eq!(doc["content_id"], changed["content_id"]);
    assert_ne!(doc["root"], changed["root"]);
    assert_eq!(
        oce(&["points", STAGE, "--namespace", "#"], b"").report()["errors"][0]["code"],
        "invalid-namespace"
    );
}

#[test]
fn terminal_rendering_never_selects_the_product() {
    for (flag, terminal, shown) in [
        ("auto", true, true),
        ("auto", false, false),
        ("always", false, true),
        ("never", true, false),
    ] {
        for (input, expected) in [(fence("json"), 0), ("{}", 2)] {
            let mut out = Vec::new();
            let mut err = Vec::new();
            let exit = oce_cli::run(
                ["oce", "--render", flag, "points", "--from", "cxf", "-"],
                &mut oce_cli::Streams {
                    stdin: &mut input.as_bytes(),
                    stdout: &mut out,
                    stderr: &mut err,
                    stderr_is_terminal: terminal,
                },
            );
            assert_eq!(exit.code(), expected);
            assert_eq!(!err.is_empty(), shown);
            assert_eq!(out.starts_with(b"List:"), expected == 0);
            if expected == 2 {
                assert_eq!(serde_json::from_slice::<Value>(&out).unwrap()["ok"], false);
            }
        }
    }
}

#[test]
fn off_never_removes_keys_and_settings_do_not_follow_aliases() {
    let mut doc = gain();
    for (setting, state, n) in [
        (None, "off-by-default", 0),
        (Some(false), "explicit-off", 0),
        (Some(true), "on", 2),
    ] {
        let mut io = json!({"controlledDevice":"Pump"});
        if let Some(b) = setting {
            io["generatePointlist"] = json!(b);
        }
        doc["@graph"][0]["urn:oce:io"] = json!(io.to_string());
        for args in [&["points"][..], &["points", "--all"], &["doc"]] {
            let r = report(args, &doc);
            assert_eq!(r["content_id"], ID);
            assert_eq!(r["controlled_device"], "Pump");
            assert_eq!(r["root"], "urn:gain");
            assert_eq!(r["list_request"], state);
            assert_eq!(r["enabled_empty"], false);
            assert_eq!(r["counts"]["listed"], n);
            if r.get("points").is_some() {
                assert_eq!(r["points"].as_array().unwrap().len(), n);
                continue;
            }
            assert_eq!(row(&r["keys"], "urn:gain.u")["required"], true);
            assert_eq!(row(&r["keys"], "urn:gain.g.y")["diagnostic_output"], true);
            let alias = row(&r["keys"], "urn:gain.y");
            assert_eq!(alias["receipt"], true);
            assert_eq!(alias["connector"], false);
            assert_eq!(alias["direction"], Value::Null);
            assert_eq!(alias["driver"], "urn:gain.g.y");
            if n == 0 {
                assert_eq!(r["declarations"][0]["list_omission"], state);
            }
        }
    }
    let mut shared: Value = serde_json::from_slice(include_bytes!(
        "../../../oce-cxf/tests/fixtures/g36/cooling_only_active_air_flow.jsonld"
    ))
    .unwrap();
    let before = report(&["doc"], &shared);
    let root = "http://example.org#g36.source.cooling_only_active_air_flow";
    let first = format!("{root}.VActMin_flow");
    let second = format!("{root}.VActHeaMax_flow");
    for node in shared["@graph"].as_array_mut().unwrap() {
        if node["@id"] == first {
            node["urn:oce:io"] = json!(r#"{"trend":{"interval":0,"enable":false}}"#);
        }
        if node["@id"] == second {
            node["urn:oce:io"] = json!(r#"{"trend":{"interval":0.25}}"#);
        }
    }
    let after = report(&["doc"], &shared);
    assert_eq!(before["content_id"], after["content_id"]);
    let a = row(&after["declarations"], &first);
    let b = row(&after["declarations"], &second);
    assert_eq!(a["driver"], format!("{root}.actMin.y"));
    assert_eq!(a["driver"], b["driver"]);
    assert_eq!(
        a["settings"]["trend"],
        json!({"enable":false,"enabled":false,"cadence":"on-change","interval_seconds":{"bits":"0000000000000000","value":0.0}})
    );
    assert_eq!(b["settings"]["trend"]["interval_seconds"]["value"], 0.25);
    assert_eq!(after["connectors"], before["connectors"]);
}

#[test]
fn direct_wire_is_a_receipt_not_an_alias() {
    let mut doc: Value = serde_json::from_slice(include_bytes!(
        "../../../oce-api/tests/fixtures/content_id/pass_through.jsonld"
    ))
    .unwrap();
    let r = report(&["doc"], &doc);
    assert_eq!(
        r["counts"],
        json!({"aliases":1,"connectors":4,"declarations":4,"listed":0,"receipts":2,"required_inputs":2,"signal_classes":{"AI":2,"AO":2,"DI":0,"DO":0,"EI":0,"EO":0}})
    );
    let a = "http://example.org#ex.pass.a";
    let b = "http://example.org#ex.pass.b";
    for (key, peer) in [(a, b), (b, a)] {
        assert_eq!(
            row(&r["declarations"], key)["links"],
            json!([{"kind":"wire","peer":peer}])
        );
        let k = row(&r["keys"], key);
        assert_eq!(k["connector"], true);
        assert_eq!(k["driver"], Value::Null);
        assert_eq!(k["receipt"], key == b);
        assert_eq!(k["required"], key == a);
        assert_eq!(k["diagnostic_output"], false);
    }
    for n in doc["@graph"].as_array_mut().unwrap() {
        if n["@id"] == a || n["@id"] == b {
            n["@type"] = json!(if n["@id"] == a {
                "S231:IntegerInput"
            } else {
                "S231:IntegerOutput"
            });
            n["S231:isOfDataType"]["@id"] = json!("S231:Integer");
            n.as_object_mut().unwrap().remove("S231:unit");
            if n["@id"] == a {
                n["S231:min"] = json!(i64::MIN);
                n["S231:max"] = json!(9007199254740993i64);
            }
        }
    }
    let r = report(&["points", "--all"], &doc);
    for table in ["keys", "connectors", "declarations"] {
        assert_eq!(
            row(&r[table], a)["domain"],
            json!({"kind":"Integer","min":"-9223372036854775808","max":"9007199254740993"})
        );
    }
}

#[test]
fn omissions_survive_off_and_enabled_empty_is_distinct() {
    let mut doc = gain();
    let nodes = doc["@graph"].as_array_mut().unwrap();
    nodes[0]["S231:hasInput"] = json!([{"@id":"urn:spare"}]);
    nodes[0]["S231:hasOutput"] = json!([{"@id":"urn:idle"}]);
    // Keep a real internal connector even with no executable boundary.
    nodes[1]["@type"] =
        json!("http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant");
    nodes[1].as_object_mut().unwrap().remove("S231:hasInput");
    nodes[4]
        .as_object_mut()
        .unwrap()
        .remove("S231:isConnectedTo");
    nodes.truncate(5);
    nodes.remove(3);
    nodes.push(json!({"@id":"urn:spare","@type":"S231:RealInput","S231:isOfDataType":{"@id":"S231:Real"},"S231:min":-0.0}));
    nodes.push(
        json!({"@id":"urn:idle","@type":"S231:RealOutput","S231:isOfDataType":{"@id":"S231:Real"}}),
    );
    for on in [true, false] {
        doc["@graph"][0]["urn:oce:io"] = json!(json!({"generatePointlist":on}).to_string());
        let r = report(&["doc"], &doc);
        assert_eq!(r["enabled_empty"], on);
        assert_eq!(r["counts"]["connectors"], 1);
        assert_eq!(r["counts"]["listed"], 0);
        let spare = row(&r["declarations"], "urn:spare");
        assert_eq!(spare["execution_omission"], "unused-input");
        assert_eq!(spare["domain"]["min"]["bits"], "8000000000000000");
        assert_eq!(
            spare["list_omission"],
            if on { "not-executable" } else { "explicit-off" }
        );
        assert_eq!(
            row(&r["declarations"], "urn:idle")["execution_omission"],
            "undriven-output"
        );
    }
}

#[test]
fn warning_codes_are_capped_independently_of_declarations() {
    for n in [0, 64, 65] {
        let mut doc = gain();
        let nodes = doc["@graph"].as_array_mut().unwrap();
        for i in 0..n {
            let id = format!("urn:unused:{i}");
            nodes[0]["S231:hasInput"]
                .as_array_mut()
                .unwrap()
                .push(json!({"@id":id}));
            nodes.push(
                json!({"@id":id,"@type":"S231:RealInput","S231:isOfDataType":{"@id":"S231:Real"}}),
            );
        }
        let r = report(&["doc"], &doc);
        assert_eq!(r["load_warnings_total"], n);
        assert_eq!(r["load_warnings"].as_array().unwrap().len(), n.min(64));
        assert_eq!(r["declarations"].as_array().unwrap().len(), n + 2);
    }
}

#[test]
fn enum_declarations_keep_the_legal_class_range_without_becoming_connectors() {
    let mut d = gain();
    let nodes = d["@graph"].as_array_mut().unwrap();
    nodes[0]["S231:hasInput"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:option"}));
    nodes.push(json!({"@id":"urn:option","@type":"S231:IntegerInput","S231:isOfDataType":{"@id":"http://example.org#Buildings.Controls.OBC.CDL.Types.SimpleController"}}));
    let r = report(&["doc"], &d);
    let option = row(&r["declarations"], "urn:option");
    assert_eq!(option["type"], "Enum");
    assert_eq!(
        option["domain"],
        json!({"class":"CDL.Types.SimpleController","kind":"Enum","min":1,"max":4})
    );
    assert_eq!(option["domain"], row(&r["keys"], "urn:option")["domain"]);
    assert_eq!(r["counts"]["signal_classes"]["EI"], 0);
}

#[test]
fn configured_name_uses_endpoint_side_and_position_even_for_folded_targets() {
    let text=b"sequence add\nderived_from none\nin u : Real\nout y : Real\nblock s = CDL.Reals.MultiSum(nin = 3)\nu -> s.u_1\nu -> s.u_2\nu -> s.u_3\ns.y -> y\n";
    let run = oce(&["doc", "--json", "--from", "text", "-"], text);
    assert_eq!(run.code, 0, "{}", run.stdout_text());
    let r = run.report();
    let links = r["declarations"][0]["links"].as_array().unwrap();
    assert_eq!(links.len(), 3);
    for (i, l) in links.iter().enumerate() {
        let v = &l["vocabulary"];
        assert_eq!(l["port"], i);
        assert_eq!(v["port"], format!("u_{}", i + 1));
        assert_eq!(v["connector"]["name"], "u");
        assert_eq!(v["connector"]["element"], json!([i + 1]));
    }
}

#[test]
fn matrix_elements_follow_the_configured_side_and_index() {
    let path = "../oce-author/tests/fixtures/text/every_element.oce";
    let run = oce(&["doc", "--json", path], b"");
    assert_eq!(run.code, 0, "{}", run.stdout_text());
    let doc = run.report();
    let mut seen = Vec::new();
    for d in doc["declarations"].as_array().unwrap() {
        for link in d["links"].as_array().unwrap() {
            let v = &link["vocabulary"];
            if v["class"] == "CDL.Reals.MatrixGain" {
                let base = if link["direction"] == "in" { "u" } else { "y" };
                let n = link["port"].as_u64().unwrap() + 1;
                assert_eq!(v["connector"]["name"], base);
                assert_eq!(v["connector"]["element"], json!([n]));
                assert_eq!(v["port"], format!("{base}_{n}"));
                seen.push(v["port"].as_str().unwrap());
            }
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, ["u_1", "u_2", "y_1", "y_2"]);
}

#[test]
fn mixed_boundary_links_keep_the_child_and_both_wire_ends() {
    let graph: Value = serde_json::from_slice(include_bytes!(
        "../../../oce-cxf/tests/fixtures/g36/multizone_vav_return_fan_airflow_tracking.jsonld"
    ))
    .unwrap();
    let path = |suffix: &str| {
        format!("http://example.org#g36.source.multizone_vav_return_fan_airflow_tracking.{suffix}")
    };
    let input = path("u1SupFan");
    let output = path("y1RetFan");
    for args in [&["points", "--all"][..], &["doc"]] {
        let r = report(args, &graph);
        let links = &row(&r["declarations"], &input)["links"];
        assert_eq!(links.as_array().unwrap().len(), 2);
        assert_eq!(links[0]["iri"], path("swi.u2"));
        assert_eq!(links[0]["owner"], path("swi"));
        assert_eq!(links[0]["port"], 1);
        assert_eq!(links[0]["direction"], "in");
        assert_eq!(links[1], json!({"kind":"wire","peer":output}));
        assert_eq!(
            row(&r["declarations"], &output)["links"],
            json!([{"kind":"wire","peer":input}])
        );
        if args[0] == "doc" {
            assert_eq!(links[0]["vocabulary"]["port"], "u2");
        }
    }
}

#[test]
fn a_folded_child_can_change_without_changing_the_computation_id() {
    let mut graph = gain();
    let id = json!("urn:renamed.u");
    graph["@graph"][1]["S231:hasInput"][0]["@id"] = id.clone();
    graph["@graph"][3]["@id"] = id.clone();
    graph["@graph"][5]["S231:isConnectedTo"][0]["@id"] = id.clone();
    for args in [&["points"][..], &["points", "--all"], &["doc"]] {
        let mut expected = report(args, &gain());
        let rows = if expected.get("points").is_some() {
            "points"
        } else {
            "declarations"
        };
        let iri = &mut expected[rows][0]["links"][0]["iri"];
        assert_eq!(iri, "urn:gain.g.u");
        *iri = id.clone();
        assert_eq!(expected["content_id"], ID);
        assert_eq!(report(args, &graph), expected);
    }
}

#[test]
fn warning_only_wire_and_cxf_keep_their_own_diagnostics() {
    let text = include_str!("fixtures/inputs/stage_zero_hold.oce");
    let wire = support::diff_inputs::wire(text);
    let cxf = support::diff_inputs::emitted(text);
    for (form, bytes) in [("wire", wire.as_bytes()), ("cxf", cxf.as_slice())] {
        let args = ["points", "--json", "--from", form, "-"];
        case(&format!("points_warning_{form}"), 0, &args, bytes);
        let r = oce(&args, bytes).report();
        assert_eq!(
            r["load_warnings"],
            json!(["stage-zero-hold", "stage-zero-hold"])
        );
        assert_eq!(r["load_warnings_total"], 2);
        assert_eq!(
            r["findings"].as_array().unwrap().len(),
            if form == "wire" { 2 } else { 0 }
        );
        assert_eq!(r.get("stages").is_some(), form == "wire");
    }
}

#[test]
fn every_loaded_corpus_document_joins_without_losing_a_role() {
    let mut count = 0;
    for path in support::tracked_cxf_documents() {
        let relative = format!("../../../{path}");
        let bytes = std::fs::read(support::crate_dir().join(&relative)).unwrap();
        let mut engine = oce_api::Engine::new();
        if engine.load_cxf(&bytes).is_err() {
            continue;
        }
        let run = oce(&["doc", "--json", &relative], b"");
        assert_eq!(run.code, 0, "{path}: {}", run.stdout_text());
        let r = run.report();
        let io = engine.io();
        assert_eq!(
            r["root"],
            engine.semantic_interface().unwrap().root.as_ref()
        );
        assert_eq!(r["connectors"].as_array().unwrap().len(), io.len());
        assert_eq!(
            r["declarations"].as_array().unwrap().len(),
            io.declarations().count()
        );
        let keys = r["keys"].as_array().unwrap();
        assert_eq!(keys.len(), io.keys().count());
        for ((path, role), actual) in io.keys().zip(keys) {
            assert_eq!(actual["path"], path);
            assert_eq!(actual["required"], role.required);
            assert_eq!(actual["receipt"], role.receipt);
            assert_eq!(actual["diagnostic_output"], role.diagnostic_output);
            assert_eq!(actual["driver"].as_str(), role.driver.as_deref());
        }
        count += 1;
    }
    assert!(count >= 46);
}

#[test]
#[ignore = "OCE_AHU_GRAPH: library ebeca1a8 faults/ahu/AHU-0023/graph.cxf.jsonld"]
fn independent_ahu_counts_and_wiring() {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(std::env::var_os("OCE_AHU_GRAPH").unwrap()).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&bytes)),
        "160e37b8ba66874ccb280ac789b195f3c71ce77be4869d49c93da8b5c8515bdd"
    );
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    let root = "urn:open-control-library:bundle:ahu_0023";
    let key = |name: &str| format!("{root}.{name}");
    let mut baseline = None;
    for listed in [0, 5] {
        if listed == 5 {
            doc["@graph"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|n| n["@id"] == root)
                .unwrap()["urn:oce:io"] = json!(r#"{"generatePointlist":true}"#);
        }
        for args in [&["points"][..], &["points", "--all"], &["doc"]] {
            let r = report(args, &doc);
            assert_eq!(r["root"], root);
            assert_eq!(
                &r["content_id"],
                baseline.get_or_insert(r["content_id"].clone())
            );
            assert_eq!(
                r["counts"],
                json!({"aliases":2,"connectors":69,"declarations":5,"listed":listed,"receipts":2,"required_inputs":3,"signal_classes":{"AI":30,"AO":18,"DI":11,"DO":10,"EI":0,"EO":0}})
            );
            if let Some(points) = r.get("points") {
                assert_eq!(points.as_array().unwrap().len(), listed);
                continue;
            }
            for (name, count) in [
                ("Supply_Air_Temperature_Setpoint", 4),
                ("SoftwareSignal__sample_ok", 3),
                ("SoftwareSignal__local_day", 1),
            ] {
                assert_eq!(row(&r["keys"], &key(name))["required"], true);
                let links = row(&r["declarations"], &key(name))["links"]
                    .as_array()
                    .unwrap();
                assert_eq!(links.len(), count);
                if count == 4 {
                    assert!(links.iter().any(|l| l["iri"] == key("withLow.u2")
                        && l["owner"] == key("withLow")
                        && l["port"] == 1
                        && l["direction"] == "in"));
                }
            }
            for (out, driver) in [("yDayOk", "evaluable.y"), ("yFault", "fault.y")] {
                let k = row(&r["keys"], &key(out));
                assert_eq!(k["driver"], key(driver));
                assert_eq!(k["receipt"], true);
                assert_eq!(k["connector"], false);
            }
        }
    }
}
