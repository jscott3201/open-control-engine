//! Independent engineering literals, presence, admission and source identities.
use crate::support;
use oce_author::{
    Boundary, BuildError, EmitOptions, Identifier, ImportErrorKind, ImportOptions, IoFaultKind,
    Physical, PortSettings, RootSettings, Sequence, SequenceBuilder, SignalType, TrendRequest,
    WireError, emit, fmt_text, from_wire_str, import_cxf, parse_text, print_text, to_wire_string,
};
use serde_json::{Value, json};

const ROOT: &str = "urn:plant:Floor.fan";
const KEY: &str = "urn:oce:io";

fn model() -> Sequence {
    let port = |name| Boundary::new(Identifier::new(name).unwrap(), SignalType::Real);
    let mut input = port("reading");
    input.io = Some(PortSettings {
        physical: Some(Physical::Sensor),
        hardwired: Some(false),
        trend: Some(TrendRequest {
            interval: 0.125,
            enable: Some(false),
        }),
    });
    let mut output = port("result");
    output.io = Some(PortSettings {
        trend: Some(TrendRequest {
            interval: 0.0,
            enable: None,
        }),
        ..Default::default()
    });
    SequenceBuilder::new("fan")
        .unwrap()
        .root_prefix("Floor")
        .unwrap()
        .io(RootSettings {
            generate_pointlist: Some(false),
            controlled_device: Some("泵 🌀".into()),
        })
        .unwrap()
        .input(input)
        .unwrap()
        .output(output)
        .unwrap()
        .block("leaf", "CDL.Reals.Abs")
        .unwrap()
        .connect("reading", "leaf.u")
        .unwrap()
        .connect("leaf.y", "result")
        .unwrap()
        .build()
}

fn forms(s: &Sequence) {
    let text = print_text(s).unwrap();
    assert_eq!(fmt_text(&text).unwrap(), text);
    assert_eq!(&parse_text(&text).unwrap(), s);
    let wire = to_wire_string(s).unwrap();
    assert!(wire.is_ascii());
    let obj: Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(
        obj["io"],
        json!({"generatePointlist":false,"controlledDevice":"泵 🌀"})
    );
    assert_eq!(
        obj["inputs"][0]["io"],
        json!({"physical":"sensor","hardwired":false,"trend":{"interval":0.125,"enable":false}})
    );
    assert_eq!(obj["outputs"][0]["io"], json!({"trend":{"interval":0}}));
    let parsed = from_wire_str(&wire).unwrap();
    assert_eq!(&parsed, s);
    assert_eq!(to_wire_string(&parsed).unwrap(), wire);
}

fn source() -> Vec<u8> {
    emit(&model(), &EmitOptions::new().with_namespace("urn:plant:")).unwrap()
}

#[test]
fn source_settings_and_expanded_identities_survive_author_and_engine_exchange() {
    forms(&model());
    let bytes = source();
    let engine = support::cxf::load_clean(&bytes);
    assert!(engine.point_list().is_empty());
    for doc in [bytes.clone(), engine.export_cxf().unwrap().bytes] {
        let value: Value = serde_json::from_slice(&doc).unwrap();
        let graph = value["@graph"].as_array().unwrap();
        assert_eq!(graph.iter().filter(|n| n.get(KEY).is_some()).count(), 3);
        for (suffix, expected) in [
            (
                "",
                r#"{"generatePointlist":false,"controlledDevice":"泵 🌀"}"#,
            ),
            (
                ".reading",
                r#"{"physical":"sensor","hardwired":false,"trend":{"interval":0.125,"enable":false}}"#,
            ),
            (".result", r#"{"trend":{"interval":0}}"#),
        ] {
            let node = graph
                .iter()
                .find(|n| n["@id"] == format!("{ROOT}{suffix}"))
                .unwrap();
            assert_eq!(node[KEY], expected);
        }
        let mut imported = support::imported(&doc);
        forms(&imported);
        assert_eq!(imported.origin_root.as_deref(), Some(ROOT));
        assert_eq!(emit(&imported, &EmitOptions::new()).unwrap(), bytes);
        let map = imported.rebase("urn:new:", |_, _, _| true).unwrap();
        assert_eq!(
            map["urn:plant:Floor.fan.reading"],
            "urn:new:Floor.fan.reading"
        );
        forms(&imported);
        imported.inputs[0].name = Identifier::new("different").unwrap();
        assert!(emit(&imported, &EmitOptions::new()).is_err());
    }
}

#[test]
fn omitted_settings_round_trip_but_explicit_null_is_not_absence() {
    let mut s = model();
    s.io = None;
    s.inputs[0].io = None;
    s.outputs[0].io = None;
    let wire = to_wire_string(&s).unwrap();
    assert!(!wire.contains("\"io\""));
    assert_eq!(
        to_wire_string(&from_wire_str(&wire).unwrap()).unwrap(),
        wire
    );
    for path in ["io", "inputs[0].io", "outputs[0].io"] {
        let mut doc: Value = serde_json::from_str(&wire).unwrap();
        let owner = match path {
            "io" => &mut doc,
            "inputs[0].io" => &mut doc["inputs"][0],
            _ => &mut doc["outputs"][0],
        };
        owner["io"] = Value::Null;
        let WireError::Io {
            fault,
            path: actual,
            at: Some(_),
            ..
        } = from_wire_str(&doc.to_string()).unwrap_err()
        else {
            panic!("expected typed shape refusal at {path}")
        };
        assert_eq!(actual, path);
        assert_eq!(fault.code(), "io-shape");
    }
}

#[test]
fn original_tokens_and_decoded_duplicates_reach_the_same_codec() {
    let wire = to_wire_string(&model()).unwrap();
    let text = print_text(&model()).unwrap();
    let cxf = String::from_utf8(source()).unwrap();
    for (before, after, code) in [
        ("0.125", "4294967295.0000000001", "io-value"),
        ("0.125", "-0", "io-value"),
        ("0.125", "1e-400", "io-value"),
        ("sensor", "actuator", "io-conflict"),
        ("hardwired", "notKnown", "io-shape"),
        ("hardwired", "controlledDevice", "io-placement"),
        ("0.125", r#"0.125,"\u0069nterval":0"#, "io-duplicate"),
    ] {
        let WireError::Io {
            fault, at: Some(_), ..
        } = from_wire_str(&wire.replace(before, after)).unwrap_err()
        else {
            panic!("{after}")
        };
        assert_eq!(fault.code(), code);
        let quoted = serde_json::to_string(after).unwrap();
        let escaped = &quoted[1..quoted.len() - 1];
        let error = parse_text(&text.replace(before, escaped)).unwrap_err();
        assert_eq!(error.io.unwrap().code(), code);
        let error = import_cxf(
            cxf.replace(before, escaped).as_bytes(),
            &ImportOptions::new(),
        )
        .unwrap_err();
        let ImportErrorKind::Io { source: fault, .. } = error.kind else {
            panic!("{error}")
        };
        assert_eq!(fault.subject, "urn:plant:Floor.fan.reading");
        assert_eq!(fault.code(), code);
    }
}

#[test]
fn aliases_nested_properties_and_competing_requests_cannot_be_ignored() {
    let original: Value = serde_json::from_slice(&source()).unwrap();
    for key in [
        "base:io",
        "S231:controlledDevice",
        "http://data.ashrae.org/S231#generatePointlist",
        KEY,
    ] {
        let mut doc = original.clone();
        doc["@context"]["base"] = json!("urn:oce:");
        doc["@graph"][0]["S231:translationSoftware"] = json!({(key):"{}"});
        let error =
            import_cxf(&serde_json::to_vec(&doc).unwrap(), &ImportOptions::new()).unwrap_err();
        assert!(
            matches!(error.kind,ImportErrorKind::Io { source: ref e, .. } if e.kind==IoFaultKind::Placement),
            "{error}"
        );
    }
    let mut doc = original;
    let leaf = doc["@graph"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["@id"] == "urn:plant:Floor.fan.leaf")
        .unwrap();
    leaf[KEY] = json!(r#"{"generatePointlist":true}"#);
    let error = import_cxf(&serde_json::to_vec(&doc).unwrap(), &ImportOptions::new()).unwrap_err();
    assert!(
        matches!(error.kind,ImportErrorKind::Io { source: e, .. } if e.kind==IoFaultKind::Placement)
    );
}

#[test]
fn repeated_settings_and_invalid_models_refuse_before_output() {
    let settings = model().io.unwrap();
    let builder = SequenceBuilder::new("fan")
        .unwrap()
        .io(settings.clone())
        .unwrap();
    assert!(
        matches!(builder.io(settings),Err(BuildError::Io { source: e, .. }) if e.kind==IoFaultKind::Duplicate)
    );
    let error = parse_text(
        r#"sequence fan @io("{\"generatePointlist\":false}") @io("{}")
derived_from none
"#,
    )
    .unwrap_err();
    assert_eq!(error.io.unwrap().kind, IoFaultKind::Duplicate);
    let mut s = model();
    s.inputs[0].io.as_mut().unwrap().physical = Some(Physical::Actuator);
    assert!(matches!(
        to_wire_string(&s),
        Err(WireError::Io { at: None, .. })
    ));
    assert!(matches!(
        print_text(&s),
        Err(oce_author::PrintError::Io { .. })
    ));
    let oce_author::EmitError::Invalid { findings, .. } =
        emit(&s, &EmitOptions::new().with_namespace("urn:plant:")).unwrap_err()
    else {
        panic!()
    };
    assert_eq!(findings[0].subject, "reading");
    let fault = findings[0].io.as_ref().unwrap();
    assert_eq!(fault.subject, "urn:plant:Floor.fan.reading");
    assert_eq!(fault.code(), "io-conflict");
}

#[test]
fn outer_escapes_are_charged_before_unquoting() {
    let cxf = String::from_utf8(source()).unwrap();
    let text = print_text(&model()).unwrap();
    let raw = r#"{\"trend\":{\"interval\":0}}"#;
    for size in [4096, 4097] {
        let extra = size - raw.len();
        let padded = format!(
            "{}{}{}",
            r"\u0020".repeat(extra / 6),
            " ".repeat(extra % 6),
            raw
        );
        let read = import_cxf(cxf.replace(raw, &padded).as_bytes(), &ImportOptions::new());
        let parsed = parse_text(&text.replace(raw, &padded));
        if size == 4096 {
            assert!(read.is_ok() && parsed.is_ok());
        } else {
            assert!(
                matches!(read.unwrap_err().kind,ImportErrorKind::Io { source: e, .. } if e.kind==IoFaultKind::Limit)
            );
            assert_eq!(parsed.unwrap_err().io.unwrap().kind, IoFaultKind::Limit);
        }
    }
}

#[test]
fn diagnostics_use_original_byte_columns_after_escaped_keys_and_layout() {
    let wire = to_wire_string(&model())
        .unwrap()
        .replace(r#""io":{"#, r#""\u0069o":{"#)
        .replace(r#""io": {"#, "\"\\u0069o\":\n   {")
        .replace("0.125", "-0");
    let line = wire
        .lines()
        .position(|l| l.contains("\"physical\""))
        .unwrap()
        + 1;
    let err = from_wire_str(&wire).unwrap_err();
    assert_eq!(err.location(), Some(oce_author::Location::new(line, 4)));
    let text = "# note\nsequence a\nderived_from none\nin x : Real @io(  \"{}\")\n";
    let err = parse_text(text).unwrap_err();
    assert_eq!(err.location, oce_author::Location::new(4, 19));
    assert_eq!(err.io.unwrap().code(), "io-shape");
    for declaration in ["block g = CDL.Reals.Abs", "port g.u"] {
        let text = format!("sequence a\nderived_from none\n{declaration} @io(\"{{}}\")\n");
        assert_eq!(
            parse_text(&text).unwrap_err().io.unwrap().code(),
            "io-placement"
        );
    }
}

#[test]
fn root_faults_use_the_completed_header_and_the_original_argument_location() {
    for (suffix, subject) in [
        ("\n", "urn:oce:author:Floor.fan"),
        ("\n# imported\norigin_root \"urn:plant:Floor.fan\"\n", ROOT),
        (
            "\norigin_root \"urn:plant:Floor.fan\"\nin reading : Real\n",
            ROOT,
        ),
    ] {
        for (argument, code) in [
            ("\"{}\"".to_owned(), "io-shape"),
            (r#""{\"physical\":\"sensor\"}""#.to_owned(), "io-placement"),
            (format!("\"{}\"", " ".repeat(4097)), "io-limit"),
        ] {
            let text = format!(
                "# header\nsequence fan @io(  {argument}) @rootPrefix Floor\nderived_from none{suffix}"
            );
            let error = parse_text(&text).unwrap_err();
            assert_eq!(error.location, oce_author::Location::new(2, 20));
            let fault = error.io.unwrap();
            assert_eq!(fault.subject, subject);
            assert_eq!(fault.code(), code);
            assert_eq!(error.detail, fault.to_string());
        }
    }
}

#[test]
fn validation_preserves_the_writer_fault_when_ascii_escaping_exceeds_the_io_budget() {
    let mut s = model();
    s.io = Some(RootSettings {
        controlled_device: Some("é".repeat(128)),
        generate_pointlist: None,
    });
    // 283 bytes for the UTF-8 root become 795 in ASCII CXF. Each quoted
    // input request costs 93 bytes. The last input crosses only the latter cap.
    let input = s.inputs[0].clone();
    for i in 1..=11_266 {
        let mut b = input.clone();
        b.name = Identifier::new(&format!("u{i}")).unwrap();
        s.inputs.push(b);
    }
    assert!(oce_author::validate_author_side(&s).is_empty());
    let oce_author::EmitError::Invalid {
        findings: expected, ..
    } = emit(&s, &EmitOptions::new()).unwrap_err()
    else {
        panic!("expected a subject-specific writer refusal");
    };
    let findings = oce_author::validate(&s);
    assert_eq!(findings, expected);
    assert_eq!(findings.len(), 1);
    let finding = &findings[0];
    assert_eq!(finding.code, oce_author::IO_SETTINGS);
    assert_eq!(finding.subject, "u11266");
    let fault = finding.io.as_ref().unwrap();
    assert_eq!(fault.subject, "urn:oce:author:Floor.fan.u11266");
    assert_eq!(fault.kind, IoFaultKind::Limit);
    assert_eq!(fault.field, "bytes");

    let text = print_text(&s).unwrap();
    let line = text
        .lines()
        .position(|l| l.starts_with("in u11266 "))
        .unwrap()
        + 1;
    let mut placed = finding.clone();
    placed.span = Some(oce_author::Location::new(line, 4));
    assert_eq!(oce_author::validate_text(&text).unwrap().findings, [placed]);

    let oce_author::EmitError::Invalid {
        findings: custom, ..
    } = emit(&s, &EmitOptions::new().with_namespace("urn:plant:")).unwrap_err()
    else {
        panic!("expected a subject-specific writer refusal");
    };
    assert_eq!(custom[0].subject, "u11266");
    assert_eq!(
        custom[0].io.as_ref().unwrap().subject,
        "urn:plant:Floor.fan.u11266"
    );
}

#[test]
fn invalid_root_settings_keep_the_sequence_path_and_selected_namespace() {
    let mut s = model();
    s.io = Some(RootSettings::default());
    let oce_author::EmitError::Invalid { findings, .. } =
        emit(&s, &EmitOptions::new().with_namespace("urn:plant:")).unwrap_err()
    else {
        panic!("expected invalid root settings");
    };
    assert_eq!(findings[0].subject, "sequence");
    assert_eq!(findings[0].io.as_ref().unwrap().subject, ROOT);
}

#[test]
fn aggregate_counts_every_written_subject_and_stops_at_the_first_excess() {
    let raw = r#"{\"hardwired\":false}"#;
    let padded = format!("{:>4096}", raw);
    let mut text = String::from("sequence fan\nderived_from none\n");
    for i in 0..256 {
        text.push_str(&format!("in u{i} : Real @io(\"{padded}\")\n"));
    }
    let at_cap = parse_text(&text).unwrap();
    assert_eq!(at_cap.inputs.len(), 256);
    text.push_str("in excess : Real @io(\"{}\")\n");
    let error = parse_text(&text).unwrap_err();
    assert_eq!(error.location.line, 259);
    assert_eq!(error.io.unwrap().code(), "io-limit");

    let bare = r#"{"hardwired":false}"#;
    // Two quotes are escaped in the exchange spelling charged by the shared codec.
    let mut full = format!("{{{:>4093}", &bare[1..]);
    let wire = to_wire_string(&at_cap).unwrap();
    assert_eq!(from_wire_str(&wire.replace(bare, &full)).unwrap(), at_cap);
    full.insert(1, ' ');
    let error = from_wire_str(&wire.replacen(bare, &full, 1)).unwrap_err();
    assert!(matches!(error,WireError::Io{fault,at:Some(_),..} if fault.code()=="io-limit"));
}
