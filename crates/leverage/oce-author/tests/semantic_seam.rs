//! Metadata changes exchange bytes but not execution.
use crate::expected_error::expected;
use crate::support;

use oce_author::{EmitOptions, Sequence, emit};

use support::cxf::{executable, identity, load_clean};
use support::econ_enable;

fn emitted(s: &Sequence) -> String {
    String::from_utf8(emit(s, &EmitOptions::new()).expect("emit")).expect("utf8")
}

fn filled(variant: u32, unit: &str) -> Sequence {
    let mut s = econ_enable();
    for boundary in s.inputs.iter_mut().chain(s.outputs.iter_mut()) {
        boundary.records = vec![support::record(&format!("tag{variant}")); 16];
        boundary.unit =
            (boundary.value_type == oce_author::SignalType::Real).then(|| unit.to_owned());
    }
    s
}

/// The lines of `a` and `b` that differ, pairwise (the writer puts one attribute per line).
fn differing_lines<'a>(a: &'a str, b: &'a str) -> Vec<(&'a str, &'a str)> {
    assert_eq!(a.lines().count(), b.lines().count());
    a.lines().zip(b.lines()).filter(|(x, y)| x != y).collect()
}

#[test]
fn evidence_changes_only_the_cold_edition() {
    let reference = emitted(&econ_enable());
    let plain = load_clean(reference.as_bytes());
    for variant in 0..4 {
        let annotated = emitted(&filled(variant, "K"));
        assert_ne!(annotated, reference);
        let engine = load_clean(annotated.as_bytes());
        assert_eq!(
            engine.compile_blob().unwrap().bytes,
            plain.compile_blob().unwrap().bytes
        );
        assert_eq!(
            engine.state_snapshot().unwrap().as_bytes(),
            plain.state_snapshot().unwrap().as_bytes()
        );
    }
}

#[test]
fn a_unit_change_moves_only_unit_lines_and_not_the_executable() {
    let kelvin = emitted(&filled(1, "K"));
    let celsius = emitted(&filled(1, "degC"));
    let changed = differing_lines(&kelvin, &celsius);
    assert_eq!(
        changed.len(),
        2,
        "one unit line per Real boundary: {changed:?}"
    );
    for (a, b) in &changed {
        assert!(a.trim().starts_with("\"S231:unit\": \"K\""), "{a}");
        assert!(b.trim().starts_with("\"S231:unit\": \"degC\""), "{b}");
    }
    // The blob records the canonical content id, which carries boundary `unit`; everything else in the
    // blob — classes, blocks, parameters, order, connections, boundary I/O — is identical.
    let kelvin_engine = load_clean(kelvin.as_bytes());
    let celsius_engine = load_clean(celsius.as_bytes());
    assert_ne!(identity(&kelvin_engine), identity(&celsius_engine));
    assert_eq!(
        executable(&kelvin_engine),
        executable(&celsius_engine),
        "the executable is unit-blind"
    );
}

// Independent project tuples transcribed from library ebeca1a8 points/ahu.points.json
// (113–138, 389–418, 519–590) and zone.points.json (30–53). The function and
// host-computation excerpts are also the facade dictionary oracle's inputs.
const AGGREGATE: &str = r#"{"name":"Max_Zone_Damper_Position","label":"zone_dmpr_pos_max","class":"https://w3id.org/open-control/brick#Max_Zone_Damper_Position","equipment":"https://brickschema.org/schema/Brick#Air_Handling_Unit","sourceUnit":"%","unit":"http://qudt.org/vocab/unit/PERCENT","derivation":{"function":"https://w3id.org/open-control/brick#MaximumValue","inputs":["https://brickschema.org/schema/Brick#Damper_Position_Sensor"]},"provisional":true}"#;
const LOCAL_DAY: &str = r#"{"name":"SoftwareSignal__local_day","label":"local_day","class":"https://w3id.org/open-control/brick#SoftwareSignal","provisional":true,"role":{"name":"local_day","binds":"AHU-0023, AHU-0024: Pair the site's civil day with the sample gate for this instance's supply temperature or static pressure setpoint respectively."},"derivation":{"inputs":[],"computation":"Host calendar input for daily AHU reset diagnostics. Use consecutive local dates in one configured time zone; a 23 or 25 hour day advances the ordinal once. Do not use elapsed UTC days, a day-of-month, or an hourly pulse."}}"#;
const SAMPLE: &str = r#"{"name":"SoftwareSignal__sample_ok","label":"sample_ok","provisional":true,"role":{"name":"sample_ok","binds":"AHU-0023, AHU-0024: Pair the site's civil day with the sample gate for this instance's supply temperature or static pressure setpoint respectively."},"derivation":{"inputs":["https://brickschema.org/schema/Brick#Supply_Air_Temperature_Setpoint","https://brickschema.org/schema/Brick#Supply_Air_Static_Pressure_Setpoint","https://brickschema.org/schema/Brick#Fan_On_Off_Status","https://brickschema.org/schema/Brick#Speed_Sensor"],"computation":"Instance-specific host quality and fan gate: one fresh valid setpoint observation in the slot and independent fan proof, or measured speed above 20% only if no proof is installed. An off fan, bad or stale evidence, or a missing observation makes this false; keep clocking the date. This is not a physical point."}}"#;

const SITE: &str = r#"{"name":"Outside_Air_Temperature_Sensor","label":"oat","belonging":"site","sourceUnit":"°C","provisional":false}"#;
const SPACE: &str = r#"{"name":"Zone_Air_Temperature_Sensor","label":"zone_temp","belonging":"space","sourceUnit":"°C","provisional":false}"#;

use oce_api::semantic::{Claim, PROPERTY};
use oce_author::{
    Boundary, Dir, ImportOptions, SemanticRecord, SequenceBuilder, SignalType, fmt_text,
    from_wire_str, import_cxf, parse_text, print_text, to_wire_string,
};

fn through_forms(s: &Sequence) -> Sequence {
    let text = print_text(s).unwrap();
    assert_eq!(fmt_text(&text).unwrap(), text);
    let parsed = parse_text(&text).unwrap();
    assert_eq!(&parsed, s);
    let wire = to_wire_string(&parsed).unwrap();
    let read = from_wire_str(&wire).unwrap();
    assert_eq!(&read, s);
    assert_eq!(to_wire_string(&read).unwrap(), wire);
    read
}

#[test]
fn dictionary_subjects_and_source_ordinals_survive_both_writers() {
    for (name, kind, payload) in [
        ("Max_Zone_Damper_Position", SignalType::Real, AGGREGATE),
        ("SoftwareSignal__local_day", SignalType::Integer, LOCAL_DAY),
        ("SoftwareSignal__sample_ok", SignalType::Boolean, SAMPLE),
        ("Outside_Air_Temperature_Sensor", SignalType::Real, SITE),
        ("Zone_Air_Temperature_Sensor", SignalType::Real, SPACE),
    ] {
        let mut input = Boundary::new(support::id(name), kind);
        let opaque = support::record("{\"@context\":\"https://example.org/data\"}");
        let known = SemanticRecord {
            language: "OCE-Point".into(),
            version: "1".into(),
            format: "application/json".into(),
            payload: payload.into(),
        };
        input.records = vec![opaque.clone(), known.clone(), opaque, known];
        let mut output = Boundary::new(support::id("result"), kind);
        output.records = vec![support::record("independent")];
        let s = SequenceBuilder::new("example")
            .unwrap()
            .root_prefix("ahu.control")
            .unwrap()
            .input(input)
            .unwrap()
            .output(output)
            .unwrap()
            .block(
                "leaf",
                match kind {
                    SignalType::Real => "CDL.Reals.Abs",
                    SignalType::Integer => "CDL.Integers.Abs",
                    _ => "CDL.Logical.Not",
                },
            )
            .unwrap()
            .connect(name, "leaf.u")
            .unwrap()
            .connect("leaf.y", "result")
            .unwrap()
            .build();
        for ns in [
            "urn:open-control-library:bundle:",
            "https://example.org/plant#",
        ] {
            let root = format!("{ns}ahu.control.example");
            let source = emit(&through_forms(&s), &EmitOptions::new().with_namespace(ns)).unwrap();
            let imported = support::imported(&source);
            assert_eq!(imported.origin_root.as_deref(), Some(root.as_str()));
            let author = emitted(&through_forms(&imported));
            assert_eq!(author.as_bytes(), source);
            let mut e = oce_api::Engine::new();
            let _ = e.load_cxf(author.as_bytes()).unwrap();
            let loaded = e.export_cxf().unwrap().bytes;
            for bytes in [author.as_bytes(), loaded.as_slice()] {
                let again = support::imported(bytes);
                assert_eq!(again.origin_root, imported.origin_root);
                assert_eq!(again.inputs, imported.inputs);
                assert_eq!(again.outputs, imported.outputs);
                let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
                let node = doc["@graph"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|n| n["@id"] == format!("{root}.{name}"))
                    .unwrap();
                assert!(node.get("S231:unit").is_none());
                let arr: serde_json::Value =
                    serde_json::from_str(node[PROPERTY].as_str().unwrap()).unwrap();
                assert_eq!(arr[1]["payload"], payload);
                let _ = e.load_cxf(bytes).unwrap();
                let interface = e.semantic_interface().unwrap();
                assert_eq!(&*interface.root, root);
                assert_eq!(interface.declarations.len(), 2);
                for (d, b, side) in [
                    (&interface.declarations[0], &s.inputs[0], Dir::In),
                    (&interface.declarations[1], &s.outputs[0], Dir::Out),
                ] {
                    assert_eq!(d.direction, side);
                    assert_eq!(&*d.iri, format!("{root}.{}", b.name));
                    assert_eq!(d.records, b.records);
                }
                let evidence = &interface.declarations[0].projection["name"];
                assert_eq!(
                    evidence
                        .sources
                        .iter()
                        .map(|v| v.ordinal)
                        .collect::<Vec<_>>(),
                    [1, 3]
                );
                assert_eq!(evidence.sources[0].claim, Claim::Text(name.into()));
                assert_eq!(
                    evidence.effective.is_some(),
                    payload == SITE || payload == SPACE
                );
            }
            assert_eq!(e.export_cxf().unwrap().bytes, loaded);
        }
    }
}

#[test]
fn confirmed_conflict_and_tentative_disagreement_ignore_graph_order() {
    let point = |payload: &str| SemanticRecord {
        language: "OCE-Point".into(),
        version: "1".into(),
        format: "application/json".into(),
        payload: payload.into(),
    };
    let first = point(r#"{"name":"first","provisional":false}"#);
    for (other, conflict) in [
        (r#"{"name":"second","provisional":false}"#, true),
        (r#"{"name":"second","provisional":true}"#, false),
        (r#"{"name":"second"}"#, false),
    ] {
        for reverse in [false, true] {
            let mut s = econ_enable();
            let records = &mut s.inputs[0].records;
            *records = vec![first.clone(), support::record("opaque"), point(other)];
            if reverse {
                records.reverse();
            }
            let mut doc: serde_json::Value = serde_json::from_str(&emitted(&s)).unwrap();
            doc["@graph"].as_array_mut().unwrap().reverse();
            let imported = support::imported(doc.to_string().as_bytes());
            assert_eq!(imported.inputs[0].records, s.inputs[0].records);
            let e = load_clean(emitted(&through_forms(&imported)).as_bytes());
            let interface = e.semantic_interface().unwrap();
            let evidence = &interface.declarations[0].projection["name"];
            assert_eq!(evidence.conflict, conflict);
            assert_eq!(evidence.tentative_disagreement, !conflict);
            assert_eq!(
                evidence.effective,
                (!conflict).then_some(usize::from(reverse))
            );
            assert_eq!(evidence.sources[0].ordinal, 0);
            assert_eq!(evidence.sources[1].ordinal, 2);
        }
    }
}

#[test]
fn identity_is_normalized_before_lookup_and_duplicate_detection() {
    let mut model = econ_enable();
    model.inputs[0]
        .records
        .push(support::record("base:econ_enable.TOut"));
    let source = emitted(&model);
    let expected = support::imported(source.as_bytes());
    let mut doc: serde_json::Value = serde_json::from_str(&source).unwrap();
    doc["@context"]["base"] = serde_json::json!("urn:oce:author:");
    let absolute = "urn:oce:author:econ_enable";
    for compact_root in [false, true] {
        let mut mixed = doc.clone();
        for node in mixed["@graph"].as_array_mut().unwrap() {
            let id = node["@id"].as_str().unwrap();
            if (id == absolute) == compact_root {
                node["@id"] = serde_json::json!(id.replace(absolute, "base:econ_enable"));
            }
        }
        // Reference spellings are independent of the node declarations.
        for compact_refs in [false, true] {
            let mut graph = mixed.clone();
            if compact_refs {
                for node in graph["@graph"].as_array_mut().unwrap() {
                    for (key, value) in node.as_object_mut().unwrap() {
                        if key.starts_with("S231:") {
                            *value = serde_json::from_str(
                                &value.to_string().replace(absolute, "base:econ_enable"),
                            )
                            .unwrap();
                        }
                    }
                }
            }
            let text = graph.to_string();
            assert_eq!(support::imported(text.as_bytes()), expected);
            let engine = load_clean(text.as_bytes());
            assert_eq!(&*engine.semantic_interface().unwrap().root, absolute);
        }
    }
    doc["@graph"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"@id":"base:econ_enable.TOut"}));
    let text = doc.to_string();
    let err = import_cxf(text.as_bytes(), &ImportOptions::new()).unwrap_err();
    assert_eq!(err.kind, oce_author::ImportErrorKind::DuplicateId);
    assert_eq!(err.subject, "urn:oce:author:econ_enable.TOut");
    assert!(oce_api::Engine::new().load_cxf(text.as_bytes()).is_err());
}

#[test]
fn repeated_compact_references_cannot_amplify_an_unbounded_prefix() {
    let base = format!("urn:{}:", "x".repeat(65536));
    let refs = vec![serde_json::json!({"@id":"base:u"}); 129];
    let doc = serde_json::json!({"@context":{"base":base},"@graph":[
        {"@id":"urn:s", "S231:containsBlock":[], "S231:hasInput":refs}
    ]});
    let err = import_cxf(doc.to_string().as_bytes(), &ImportOptions::new()).unwrap_err();
    assert_eq!(err.code(), "too-large");
}

#[test]
fn layout_belongs_to_the_optional_origin_only_when_present() {
    let header = "sequence s\nderived_from none\n\n# before\n";
    for clause in ["", "origin_root \"urn:plant:s\"\n"] {
        let s = parse_text(&format!("{header}{clause}in u : Real\n")).unwrap();
        assert_eq!(s.inputs[0].annotations.blank_line_before, clause.is_empty());
        let (header, input) = (&s.annotations.comments, &s.inputs[0].annotations.comments);
        let (owner, other) = if clause.is_empty() {
            (input, header)
        } else {
            (header, input)
        };
        assert_eq!(owner.len(), 1);
        assert!(owner[0].contains("before"));
        assert!(other.is_empty());
        assert_eq!(parse_text(&print_text(&s).unwrap()).unwrap(), s);
    }
}

#[test]
fn compact_subjects_agree_with_engine_binding_admission() {
    let compact = emitted(&econ_enable()).replace("urn:oce:author:econ_enable", "base:s");
    for (base, accepted) in [
        ("base:plant:", false),
        ("S231:plant:", false),
        ("relative/", false),
        ("urn:", false),
        ("9abc:plant:", false),
        ("urn:bad name:", false),
        ("urn:plant:", true),
        ("base://plant/", true),
        ("https://plant/", true),
    ] {
        let mut doc: serde_json::Value = serde_json::from_str(&compact).unwrap();
        doc["@context"]["base"] = serde_json::json!(base);
        let bytes = doc.to_string();
        let mut engine = oce_api::Engine::new();
        let load = engine.load_cxf(bytes.as_bytes());
        let author = import_cxf(bytes.as_bytes(), &ImportOptions::new());
        assert_eq!(load.is_ok(), accepted, "{base}: {:?}", load.err());
        assert_eq!(
            author.is_ok(),
            accepted,
            "{base}: {:?}",
            author.as_ref().err()
        );
        if accepted {
            let root = author.unwrap().sequence.origin_root.unwrap();
            assert_eq!(root, format!("{base}s"));
            assert_eq!(&*engine.semantic_interface().unwrap().root, root);
        }
    }
}

#[test]
fn aliases_are_keys_even_in_ignored_values_but_never_inside_payloads() {
    let mut s = econ_enable();
    let opaque = support::record(r#"{"base:semantic-records":[]}"#);
    s.inputs[0].records.push(opaque.clone());
    let mut doc: serde_json::Value = serde_json::from_str(&emitted(&s)).unwrap();
    doc["@context"]["base"] = serde_json::json!("urn:oce:");
    let clean = doc.to_string();
    assert_eq!(
        support::imported(clean.as_bytes()).inputs[0].records,
        [opaque]
    );
    load_clean(clean.as_bytes());
    doc["@graph"][0]["S231:translationSoftware"] =
        serde_json::json!([{"nested":[{"base:semantic-records":"[]"}]}]);
    for text in [
        doc.to_string(),
        doc.to_string()
            .replace("base:semantic-records", r"b\u0061se:semantic-records"),
    ] {
        let error = import_cxf(text.as_bytes(), &ImportOptions::new()).unwrap_err();
        assert_eq!(error.code(), "semantic-placement");
        let error = oce_api::Engine::new()
            .load_cxf(text.as_bytes())
            .err()
            .unwrap();
        assert!(
            error
                .diagnostics()
                .iter()
                .any(|d| d.code == oce_api::DiagCode::SemanticPlacement)
        );
    }
}

#[test]
fn the_same_second_record_fault_survives_each_adapter() {
    use oce_author::{
        BuildError, EmitError, EvidenceError, ImportErrorKind, PrintError, RecordFault, WireError,
    };
    let mut s = econ_enable();
    s.inputs[0].records = vec![support::record("first"), support::record("second")];
    s.inputs[0].records[1].format = "test/example".into();
    let text = print_text(&s).unwrap().replace("test/example", "bad");
    let wire = to_wire_string(&s).unwrap().replace("test/example", "bad");
    let cxf = emitted(&s)
        .replace("test/example", "bad")
        .replace("urn:oce:author:econ_enable", "base:econ_enable")
        .replacen(
            "\"@context\": {",
            "\"@context\": {\"base\":\"urn:oce:author:\",",
            1,
        );
    let subject = "urn:oce:author:econ_enable.TOut";
    let expected = || {
        expected!(RecordFault {
            subject,
            kind: oce_api::semantic::Fault::Shape,
            ordinal: 1,
            field: "format",
        })
    };
    let error = import_cxf(cxf.as_bytes(), &ImportOptions::new()).unwrap_err();
    assert_eq!(error.subject, subject);
    assert_eq!(
        error.kind,
        expected!(ImportErrorKind::Record { source: expected() })
    );
    let parsed = parse_text(&text).unwrap_err();
    assert_eq!(parsed.code, "semantic-record");
    assert_eq!(parsed.record, expected());
    let (line, value) = wire
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("\"bad\""))
        .unwrap();
    let path = "inputs[0].records[1].format".to_owned();
    let at = oce_author::Location {
        line: (line + 1).try_into().unwrap(),
        column: (value.find("\"bad\"").unwrap() + 1).try_into().unwrap(),
    };
    assert_eq!(
        from_wire_str(&wire).unwrap_err(),
        expected!(WireError::Record {
            fault: expected(),
            path: path.clone(),
            at: Some(at)
        })
    );
    s.inputs[0].records[1].format = "bad".into();
    assert_eq!(
        print_text(&s).unwrap_err(),
        expected!(PrintError::Record { source: expected() })
    );
    assert_eq!(
        to_wire_string(&s).unwrap_err(),
        expected!(WireError::Record {
            fault: expected(),
            path,
            at: None
        })
    );
    let build = SequenceBuilder::new("econ_enable")
        .unwrap()
        .input(s.inputs[0].clone());
    assert_eq!(
        build.err().unwrap(),
        expected!(BuildError::Record { source: expected() })
    );
    let EmitError::Invalid { findings, .. } = emit(&s, &EmitOptions::new()).unwrap_err() else {
        panic!("expected findings")
    };
    assert_eq!(findings[0].record, expected());
    assert_eq!(
        s.rebase("urn:new:", |_, _, _| true).unwrap_err(),
        expected!(EvidenceError::Record { source: expected() })
    );
}

#[test]
fn escaped_property_and_outer_spelling_are_counted_before_decoding() {
    let mut s = econ_enable();
    s.inputs[0].records.push(support::record("opaque"));
    let original = emitted(&s);
    let escaped = original.replace(PROPERTY, r"\u0075rn:oce:semantic-records");
    let key = escaped.find("semantic-records\"").unwrap();
    let start = key + escaped[key..].find('[').unwrap();
    let end = start + escaped[start..].find(']').unwrap() + 1;
    let mut at = escaped;
    at.insert_str(start, &" ".repeat(512 * 1024 - (end - start)));
    assert_eq!(
        support::imported(at.as_bytes()),
        support::imported(original.as_bytes())
    );
    at.insert(start, ' ');
    let error = import_cxf(at.as_bytes(), &ImportOptions::new()).unwrap_err();
    assert_eq!(error.code(), "too-large");
}

#[test]
fn canonical_line_and_document_tuple_limits_are_inclusive() {
    let mut s = econ_enable();
    s.inputs[0].records = vec![support::record(&"a".repeat(4096)), support::record("b")];
    let text = print_text(&s).unwrap();
    let line = text.lines().find(|l| l.starts_with("in TOut ")).unwrap();
    s.inputs[0].records[1]
        .payload
        .push_str(&"b".repeat(8192 - line.len()));
    through_forms(&s);
    s.inputs[0].records[1].payload.push('b');
    assert!(print_text(&s).is_err());
    assert!(to_wire_string(&s).is_ok());

    // 256 * 16 tuples of 256 bytes including Vendor, 1 and text/plain.
    let mut builder = SequenceBuilder::new("total").unwrap();
    for i in 0..256 {
        let mut input = Boundary::new(support::id(&format!("x{i}")), SignalType::Real);
        input.records = vec![support::record(&"p".repeat(239)); 16];
        builder = builder.input(input).unwrap();
    }
    let mut at = through_forms(&builder.build());
    at.inputs[255].records[15].payload.push('p');
    assert!(to_wire_string(&at).is_err());
    assert!(print_text(&at).is_err());
    at.inputs[255].records[15].payload.truncate(1);
    let mut extra = Boundary::new(support::id("extra"), SignalType::Real);
    extra.records.push(support::record("p"));
    at.inputs.push(extra);
    assert!(to_wire_string(&at).is_err());
    assert!(print_text(&at).is_err());
}

#[test]
fn independent_wire_text_and_cxf_spellings_decode_to_the_same_bytes() {
    let wire = r#"{"sequence":"s","originRoot":"urn:plant:s","root_prefix":"","derived_from":"",
        "params":[],"blocks":[],"connections":[],"outputs":[],
        "inputs":[{"name":"u","type":"Real","guard":"","quantity":"","display_unit":"",
        "unit":"","min":[],"max":[],"originSubject":{"direction":"in","iri":"urn:plant:s.u"},
        "records":[{"language":"V","version":"1","format":"a/b","payload":"A\r\n\u202ae\u0301"}]}]}"#;
    let text = r#"sequence s
derived_from none
origin_root "urn:plant:s"
in u : Real @origin("in","urn:plant:s.u") @record("V","1","a/b","A\u000d\n\u202aé")
"#;
    let cxf = r#"{"@graph":[
        {"@id":"urn:plant:s","@type":"S231:Block","S231:containsBlock":[],
         "S231:hasInput":[{"@id":"urn:plant:s.u"}]},
        {"@id":"urn:plant:s.u","@type":"S231:RealInput","S231:isOfDataType":{"@id":"S231:Real"},
         "urn:oce:semantic-records":"[{\"language\":\"V\",\"version\":\"1\",\"format\":\"a/b\",\"payload\":\"A\\r\\n\\u202ae\\u0301\"}]"}]}"#;
    let imported = support::imported(cxf.as_bytes());
    assert_eq!(
        imported.inputs[0].records[0].payload.as_bytes(),
        b"A\r\n\xe2\x80\xaae\xcc\x81"
    );
    assert_eq!(from_wire_str(wire).unwrap(), imported);
    assert_eq!(parse_text(text).unwrap(), imported);
    assert_eq!(print_text(&imported).unwrap(), text);
    through_forms(&imported);
}

#[test]
fn hand_written_escapes_have_one_payload_position() {
    let text = r#"sequence test
derived_from none
in u : Real @record("V","1","a/b","A\r\n\t\u0000\u007f\u0085\u202a\u202e\u2066\u2069\ud83d\udd25ééé\\\"")
"#;
    let expected = "A\r\n\t\0\u{7f}\u{85}\u{202a}\u{202e}\u{2066}\u{2069}🔥éée\u{301}\\\"";
    let parsed = parse_text(text).unwrap();
    assert_eq!(
        parsed.inputs[0].records[0].payload.as_bytes(),
        expected.as_bytes()
    );
    let canonical = r#"sequence test
derived_from none
in u : Real @record("V","1","a/b","A\u000d\n\u0009\u0000\u007f\u0085\u202a\u202e\u2066\u2069🔥ééé\\\"")
"#;
    assert_eq!(print_text(&parsed).unwrap(), canonical);
    let wire = to_wire_string(&through_forms(&parsed)).unwrap();
    assert!(wire.contains(r#""payload": "A\u000d\n\u0009\u0000\u007f\u0085\u202a\u202e\u2066\u2069\ud83d\udd25\u00e9\u00e9e\u0301\\\"""#));
    let mut model = econ_enable();
    model.inputs[0].records = parsed.inputs[0].records.clone();
    let cxf = emitted(&model);
    let doc: serde_json::Value = serde_json::from_str(&cxf).unwrap();
    let node = doc["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v.get(PROPERTY).is_some())
        .unwrap();
    let inner = r#"[{"language":"V","version":"1","format":"a/b","payload":"A\u000d\u000a\u0009\u0000\u007f\u0085"#;
    assert_eq!(
        node[PROPERTY],
        format!(
            "{inner}{}",
            "\u{202a}\u{202e}\u{2066}\u{2069}🔥éée\u{301}\\\\\\\"\"}]"
        )
    );
    assert!(cxf.contains(r#"A\\u000d\\u000a\\u0009"#));
    let imported = support::imported(cxf.as_bytes());
    assert_eq!(
        through_forms(&imported).inputs[0].records,
        model.inputs[0].records
    );
    for raw in [
        '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{7f}', '\u{85}', '\r', '\t', '\0',
    ] {
        assert!(parse_text(&text.replace('A', &raw.to_string())).is_err());
        assert!(from_wire_str(&wire.replace('A', &raw.to_string())).is_err());
        let esc = format!("\\u{:04x}", raw as u32);
        assert!(parse_text(&text.replace("\"V\"", &format!("\"{esc}\""))).is_err());
        assert!(from_wire_str(&wire.replace("\"test\"", &format!("\"{esc}\""))).is_err());
    }
    for bad in [r"\ud800", r"\udfff", r"\x20"] {
        assert!(parse_text(&text.replace('A', bad)).is_err());
        assert!(from_wire_str(&wire.replace('A', bad)).is_err());
    }
    assert!(
        from_wire_str(&wire.replace("\"payload\":", r#""pay\u006coad":"other","payload":"#))
            .is_err()
    );
    assert!(from_wire_str(&wire.replace("\"payload\":", r#""pay\u006coad":"#)).is_ok());
}

#[test]
fn target_expansion_and_stale_provenance_refuse_atomically() {
    let mut s = econ_enable();
    s.inputs[0].records = vec![support::record(&"é".repeat(1024))];
    let text = print_text(&s).unwrap();
    assert_eq!(parse_text(&text).unwrap(), s);
    assert!(matches!(
        to_wire_string(&s),
        Err(oce_author::WireError::StringTooLong { limit: 4096, .. })
    ));
    s.inputs[0].records = vec![support::record(&"a".repeat(4096))];
    through_forms(&s);
    s.inputs[0].records[0].payload.replace_range(..1, "\t");
    assert!(print_text(&s).is_err());
    assert!(to_wire_string(&s).is_err());
    s.inputs[0].records = vec![support::record("urn:oce:author:econ_enable.TOut"); 2];
    let mut imported = support::imported(emitted(&s).as_bytes());
    let before = imported.clone();
    assert!(imported.rebase("urn:other:", |_, i, _| i == 0).is_err());
    assert_eq!(imported, before);
    let map = imported.rebase("urn:other:", |_, _, _| true).unwrap();
    assert_eq!(
        map["urn:oce:author:econ_enable.TOut"],
        "urn:other:econ_enable.TOut"
    );
    assert_eq!(imported.inputs[0].records, before.inputs[0].records);
    assert!(
        emit(
            &imported,
            &EmitOptions::new().with_namespace(oce_author::DEFAULT_NAMESPACE)
        )
        .is_err()
    );
    for what in 0..4 {
        let mut bad = imported.clone();
        match what {
            0 => bad.name = support::id("changed"),
            1 => bad.inputs[0].origin_subject.as_mut().unwrap().direction = Dir::Out,
            2 => bad.inputs[0].name = support::id("TOutCut"),
            _ => bad.origin_root = None,
        };
        assert!(print_text(&bad).is_err());
        assert!(to_wire_string(&bad).is_err());
        assert!(emit(&bad, &EmitOptions::new()).is_err());
    }
    let mut doc: serde_json::Value = serde_json::from_str(&emitted(&imported)).unwrap();
    doc["@context"]["base"] = serde_json::json!("urn:other:");
    let compact = doc
        .to_string()
        .replace("urn:other:econ_enable", "base:econ_enable");
    assert_eq!(support::imported(compact.as_bytes()), imported);
    for bad in [
        serde_json::json!([]),
        serde_json::json!("[{}]"),
        serde_json::json!(
            r#"[{"language":"OCE-Point","version":"1","format":"application/json","payload":"{}"}]"#
        ),
        serde_json::json!(
            r#"[{"language":"V","version":"1","format":"a/b","payload":"ok","payload":"bad"}]"#
        ),
    ] {
        let mut broken = doc.clone();
        let node = broken["@graph"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|v| v.get(PROPERTY).is_some())
            .unwrap();
        node[PROPERTY] = bad;
        assert!(import_cxf(broken.to_string().as_bytes(), &ImportOptions::new()).is_err());
    }
    doc["@graph"][0][PROPERTY] = serde_json::json!("[]");
    assert!(import_cxf(doc.to_string().as_bytes(), &ImportOptions::new()).is_err());
}
