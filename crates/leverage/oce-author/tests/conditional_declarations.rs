//! Check the authored graph before load as well as the graph the engine specializes.

use std::collections::BTreeMap;

use crate::support::{codes, cxf::corpus_fixture, edit::Document, imported};
use oce_api::{DiagnosticKey, DiagnosticSeverity, DiagnosticSubject, Engine};
use oce_author::{
    EmitError, EmitOptions, Origin, Severity, emit, from_wire_str, parse_text, print_text,
    to_wire_string, validate, validate_author_side,
};
use serde_json::Value;

/// Read reference lists independently of the importer. CXF allows a singleton or an array.
fn ids(value: &Value) -> Vec<String> {
    let mut result = Vec::new();
    for item in value
        .as_array()
        .map_or(std::slice::from_ref(value), Vec::as_slice)
    {
        if !item.is_null() {
            result.push(item["@id"].as_str().expect("IRI reference").to_owned());
        }
    }
    result.sort();
    result
}

#[derive(Debug, Default, PartialEq)]
struct Declarations {
    blocks: Vec<String>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    guards: BTreeMap<String, String>,
    edges: BTreeMap<String, Vec<String>>,
    bounds: BTreeMap<(String, &'static str), u64>,
}

fn declarations(doc: &[u8]) -> Declarations {
    let value: Value = serde_json::from_slice(doc).unwrap();
    let graph = value["@graph"].as_array().unwrap();
    let root = graph
        .iter()
        .find(|n| n.get("S231:containsBlock").is_some())
        .unwrap();
    let mut rows = Declarations {
        blocks: ids(&root["S231:containsBlock"]),
        inputs: ids(&root["S231:hasInput"]),
        outputs: ids(&root["S231:hasOutput"]),
        ..Default::default()
    };
    for node in graph {
        let id = node["@id"].as_str().unwrap();
        if let Some(expr) = node.get("S231:conditionalExpression") {
            assert_eq!(node["S231:isConditionalComponent"], true, "{id}");
            rows.guards.insert(
                id.to_owned(),
                expr.as_str()
                    .unwrap()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        let targets = ids(&node["S231:isConnectedTo"]);
        if !targets.is_empty() {
            rows.edges.insert(id.to_owned(), targets);
        }
        let Some(kind) = node["@type"].as_str() else {
            continue;
        };
        if (kind.ends_with("Input") || kind.ends_with("Output"))
            && !rows
                .inputs
                .iter()
                .chain(&rows.outputs)
                .any(|path| path == id)
        {
            for key in ["S231:min", "S231:max"] {
                if let Some(bound) = node.get(key) {
                    let number = bound
                        .as_f64()
                        .unwrap_or_else(|| bound["@value"].as_str().unwrap().parse().unwrap());
                    rows.bounds.insert((id.to_owned(), key), number.to_bits());
                }
            }
        }
    }
    rows
}

#[test]
fn both_forms_keep_every_authored_alternative_edge_and_instance_bound() {
    for (name, guards, bounds) in [
        ("ahu_economizer", 0, 4),
        ("ahu_supply_air_temp_reset", 0, 4),
        ("vav_single_zone", 0, 4),
        (
            "multizone_vav_economizer_modulations_return_fan_relief_damper",
            3,
            0,
        ),
        ("multizone_vav_outdoor_airflow_ahu", 3, 0),
        ("multizone_vav_outdoor_airflow_title24_ahu", 8, 0),
        ("multizone_vav_outdoor_airflow_title24_sumzone", 5, 0),
        ("multizone_vav_plant_requests", 29, 0),
        ("multizone_vav_supply_signals", 5, 0),
    ] {
        let original = std::fs::read(corpus_fixture(name)).unwrap();
        let expected = declarations(&original);
        assert_eq!(
            (expected.guards.len(), expected.bounds.len()),
            (guards, bounds),
            "{name}"
        );
        let model = imported(&original);
        for again in [
            from_wire_str(&to_wire_string(&model).unwrap()).unwrap(),
            parse_text(&print_text(&model).unwrap()).unwrap(),
        ] {
            let options = EmitOptions::new().with_namespace("http://example.org#");
            assert_eq!(
                declarations(&emit(&again, &options).unwrap()),
                expected,
                "{name}"
            );
        }
    }
}

const CHOICE: &str =
    "sequence Choice @rootPrefix g36.source\nderived_from none\nparam have : Boolean = false\n";
const SOURCES: &str = "block first = CDL.Reals.Sources.Constant(k = 1.0)\nblock second = CDL.Reals.Sources.Constant(k = 2.0)\n";

/// A successful load has an identity; a refused one has none. Compare every warning and
/// error key, including severity and raw subject, independently of the author's mapping.
fn outcome(bytes: &[u8]) -> (Option<String>, Vec<DiagnosticKey>) {
    let mut engine = Engine::new();
    let (id, diagnostics) = match engine.load_cxf_with_receipt(bytes) {
        Ok((receipt, _)) => (
            Some(crate::support::cxf::identity(&engine)),
            receipt.diagnostics().clone(),
        ),
        Err(failure) => (None, failure.diagnostics().clone()),
    };
    let keys = diagnostics
        .records()
        .iter()
        .map(|r| r.key())
        .filter(|key| key.severity() != DiagnosticSeverity::Info)
        .cloned()
        .collect();
    (id, keys)
}

/// Build only unconditional, unwired declarations with the existing emitter. Apply the
/// guard and connection relations directly as CXF, independently of conditional emission.
fn wiring(declarations: &str, guards: &[(&str, &str)], edges: &[(&str, &str)]) -> Document {
    let model = parse_text(&format!("{CHOICE}{declarations}")).unwrap();
    let bytes = emit(&model, &EmitOptions::new()).unwrap();
    let mut doc = Document::parse(std::str::from_utf8(&bytes).unwrap());
    let root = doc.root();
    for (owner, expression) in guards {
        let iri = format!("{root}.{owner}");
        doc.put(&iri, "S231:isConditionalComponent", true.into());
        doc.put(&iri, "S231:conditionalExpression", (*expression).into());
    }
    for (source, target) in edges {
        let source = format!("{root}.{source}");
        let target = crate::support::edit::reference(&format!("{root}.{target}"));
        doc.set(&source, |node| {
            node.entry("S231:isConnectedTo")
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .unwrap()
                .push(target);
        });
    }
    doc
}

fn assert_diagnostic(
    keys: &[DiagnosticKey],
    code: &str,
    subject: &str,
    severity: DiagnosticSeverity,
) {
    assert_eq!(keys.len(), 1, "{keys:?}");
    assert_eq!(keys[0].code(), code);
    assert_eq!(keys[0].severity(), severity);
    assert_eq!(
        keys[0].subject(),
        &DiagnosticSubject::Opaque(subject.into())
    );
}

#[test]
fn rebinding_each_guarded_library_original_matches_direct_cxf() {
    use oce_author::{Literal, MemberRef};

    for (name, parameter, binding) in [
        (
            "multizone_vav_economizer_modulations_return_fan_relief_damper",
            "have_dirCon",
            Literal::Boolean(true),
        ),
        (
            "multizone_vav_outdoor_airflow_ahu",
            "minOADes",
            Literal::Member(MemberRef::parse(
                "OutdoorAirSection.DedicatedDampersPressure",
            )),
        ),
        (
            "multizone_vav_outdoor_airflow_title24_ahu",
            "have_CO2Sen",
            Literal::Boolean(false),
        ),
        (
            "multizone_vav_outdoor_airflow_title24_sumzone",
            "have_CO2Sen",
            Literal::Boolean(false),
        ),
        (
            "multizone_vav_plant_requests",
            "heaCoi",
            Literal::Member(MemberRef::parse("HeatingCoil.Electric")),
        ),
        (
            "multizone_vav_supply_signals",
            "have_heaCoi",
            Literal::Boolean(false),
        ),
    ] {
        let mut direct = Document::read(&corpus_fixture(name));
        let sequence = imported(&direct.bytes());
        let cxf_value = match &binding {
            Literal::Boolean(v) => Value::Bool(*v),
            Literal::Member(m) => Value::String(format!(
                "Buildings.Controls.OBC.ASHRAE.G36.Types.{}",
                m.spelling()
            )),
            _ => unreachable!(),
        };
        let subject = format!("{}.{parameter}", direct.root());
        assert_ne!(direct.node(&subject)["S231:value"], cxf_value, "{name}");
        direct.put(&subject, "S231:value", cxf_value);
        let expected = outcome(&direct.bytes());
        let options = EmitOptions::new().with_namespace("http://example.org#");
        for mut model in [
            from_wire_str(&to_wire_string(&sequence).unwrap()).unwrap(),
            parse_text(&print_text(&sequence).unwrap()).unwrap(),
        ] {
            let param = model
                .params
                .iter_mut()
                .find(|p| p.name.as_str() == parameter)
                .unwrap();
            param.value = binding.clone();
            assert_eq!(
                outcome(&emit(&model, &options).unwrap()),
                expected,
                "{name}"
            );
        }
    }
}

#[test]
fn the_common_target_and_both_sources_must_be_unconditional_for_an_early_conflict() {
    for (target, wiring, subject) in [
        (
            "block sink = CDL.Reals.Abs",
            "first.y -> sink.u\nsecond.y -> sink.u",
            "connection[0]",
        ),
        ("out y : Real", "first.y -> y\nsecond.y -> y", "y"),
    ] {
        let plain = format!("{CHOICE}{SOURCES}{target}\n{wiring}\n");
        assert_eq!(
            codes(&validate_author_side(&parse_text(&plain).unwrap())),
            [("single-assignment", "connection[1]".into())]
        );
        let source = format!("{CHOICE}{SOURCES}{target} @if \"have\"\n{wiring}\n");
        // Independently put the guard and second wire on an unconditional, singly driven
        // reference document; neither the guard writer nor the multiple-driver rule builds it.
        let base = parse_text(&format!(
            "{CHOICE}{SOURCES}{target}\n{}\n",
            wiring.lines().next().unwrap()
        ))
        .unwrap();
        let options = EmitOptions::new();
        let bytes = emit(&base, &options).unwrap();
        let mut direct = Document::parse(std::str::from_utf8(&bytes).unwrap());
        let root = direct.root();
        let target_end = wiring.lines().next().unwrap().split_once(" -> ").unwrap().1;
        let owner = target_end.split('.').next().unwrap();
        direct.put(
            &format!("{root}.{owner}"),
            "S231:isConditionalComponent",
            Value::Bool(true),
        );
        direct.put(
            &format!("{root}.{owner}"),
            "S231:conditionalExpression",
            Value::String("have".into()),
        );
        direct.put(
            &format!("{root}.second.y"),
            "S231:isConnectedTo",
            serde_json::json!([{"@id": format!("{root}.{target_end}")}]),
        );
        for active in [false, true] {
            let mut sequence = parse_text(&source).unwrap();
            sequence.params[0].value = oce_author::Literal::Boolean(active);
            assert!(validate_author_side(&sequence).is_empty());
            direct.put(&format!("{root}.have"), "S231:value", Value::Bool(active));
            let expected = outcome(&direct.bytes());
            let actual = outcome(&emit(&sequence, &options).unwrap());
            assert_eq!(actual, expected);
            assert_eq!(expected.0.is_none(), active);
            let findings = validate(&sequence);
            if active {
                assert_diagnostic(
                    &expected.1,
                    "single-assignment",
                    &format!("{root}.{target_end}"),
                    DiagnosticSeverity::Error,
                );
                assert_eq!(codes(&findings), [("single-assignment", subject.into())]);
                assert_eq!(findings[0].origin, Origin::Engine);
            } else {
                assert!(findings.is_empty(), "{findings:?}");
            }
        }
    }
}

#[test]
fn an_optional_driver_neither_counts_nor_hides_two_unconditional_drivers() {
    let declarations = format!("{CHOICE}{SOURCES}in optional : Real @if \"have\"\nout y : Real\n");
    for (wires, conflict) in [
        ("optional -> y\nfirst.y -> y\n", None),
        ("optional -> y\nfirst.y -> y\nsecond.y -> y\n", Some(2)),
        ("first.y -> y\noptional -> y\nsecond.y -> y\n", Some(2)),
        ("first.y -> y\nsecond.y -> y\noptional -> y\n", Some(1)),
    ] {
        let sequence = parse_text(&format!("{declarations}{wires}")).unwrap();
        let expected: Vec<_> = conflict
            .into_iter()
            .map(|index| ("single-assignment", format!("connection[{index}]")))
            .collect();
        assert_eq!(codes(&validate_author_side(&sequence)), expected, "{wires}");
    }
}

#[test]
fn guards_are_checked_without_specializing_even_for_plain_emission() {
    let source = format!(
        "{CHOICE}param coil : HeatingCoil = HeatingCoil.WaterBased\nparam pi : Boolean = true\nblock sink = CDL.Reals.Abs\nblock src = CDL.Reals.Sources.Constant(k = 1.0)\nsrc.y -> sink.u\n"
    );
    let mut model = parse_text(&source).unwrap();
    for bad in [
        "",
        "!missing",
        "true",
        "pi",
        "sink.u",
        "have + 1",
        "have == HeatingCoil.WaterBased",
        "coil",
        "coil == CoolingCoil.WaterBased",
        "coil == HeatingCoil.Unknown",
        "coil == Buildings.Controls.OBC.ASHRAE.G36.Types.HeatingCoil.WaterBased",
        "!(have or have)",
    ] {
        model.blocks[0].guard = Some(bad.into());
        let expected = [("invalid-guard", "sink".to_owned())];
        assert_eq!(codes(&validate_author_side(&model)), expected, "{bad}");
        let Err(EmitError::Invalid { 0: findings, .. }) = emit(&model, &EmitOptions::new()) else {
            panic!("{bad}: emitted")
        };
        assert_eq!(codes(&findings), expected);
    }
    model.blocks[0].guard = Some("!have and (coil != HeatingCoil.WaterBased or have)".into());
    let emitted = emit(&model, &EmitOptions::new()).unwrap();
    assert!(
        std::str::from_utf8(&emitted)
            .unwrap()
            .contains("coil != Buildings.Controls.OBC.ASHRAE.G36.Types.HeatingCoil.WaterBased")
    );
    assert!(validate(&model).is_empty());
}

#[test]
fn guard_budgets_accept_the_boundary_and_refuse_one_past_it() {
    let mut model = parse_text(&format!("{CHOICE}{SOURCES}")).unwrap();
    let nested = |depth| format!("{}have{}", "(".repeat(depth), ")".repeat(depth));
    let chain = std::iter::repeat_n("have", 30)
        .collect::<Vec<_>>()
        .join(" and ");
    let padded = format!("have{}", " ".repeat(oce_author::MAX_WIRE_STRING_BYTES - 4));
    for (guard, accepted) in [
        (nested(12), true),
        (nested(13), false),
        (format!("!{chain}"), true),
        (format!("{chain} and have"), false),
        (padded.clone(), true),
        (format!("{padded} "), false),
    ] {
        model.blocks[0].guard = Some(guard);
        if accepted {
            let bytes = emit(&model, &EmitOptions::new()).unwrap();
            assert!(outcome(&bytes).0.is_some());
        } else {
            assert_eq!(
                codes(&validate_author_side(&model)),
                [("invalid-guard", "first".into())]
            );
            assert!(matches!(
                emit(&model, &EmitOptions::new()),
                Err(EmitError::Invalid { .. })
            ));
        }
    }
}

#[test]
fn both_serializations_preserve_surviving_fan_out_alternatives_and_root_slots() {
    let graph =
        format!("{SOURCES}block sink = CDL.Reals.Abs\nin u : Real\nout y : Real\nout z : Real\n");
    let mut doc = wiring(
        &graph,
        &[
            ("first", "have"),
            ("second", "!have"),
            ("sink", "have"),
            ("u", "have"),
            ("y", "have"),
        ],
        &[
            ("first.y", "z"),
            ("second.y", "z"),
            ("u", "sink.u"),
            ("sink.y", "y"),
        ],
    );
    let root = doc.root();
    for active in [false, true] {
        doc.put(&format!("{root}.have"), "S231:value", active.into());
        let expected = outcome(&doc.bytes());
        assert!(
            expected.0.is_some() && expected.1.is_empty(),
            "{expected:?}"
        );
        let original = imported(&doc.bytes());
        for model in [
            parse_text(&print_text(&original).unwrap()).unwrap(),
            from_wire_str(&to_wire_string(&original).unwrap()).unwrap(),
        ] {
            let bytes = emit(&model, &EmitOptions::new()).unwrap();
            assert_eq!(declarations(&bytes), declarations(&doc.bytes()));
            assert_eq!(outcome(&bytes), expected);
            let engine = crate::support::cxf::load_clean(&bytes);
            let slots = engine.frame_slots().unwrap();
            let inputs = active
                .then(|| format!("{root}.u"))
                .into_iter()
                .collect::<Vec<_>>();
            let outputs = active
                .then(|| format!("{root}.y"))
                .into_iter()
                .chain([format!("{root}.z")])
                .collect::<Vec<_>>();
            assert_eq!(
                slots
                    .inputs()
                    .iter()
                    .map(|i| i.path.as_str())
                    .collect::<Vec<_>>(),
                inputs
            );
            assert_eq!(slots.outputs(), outputs);
        }
    }
    // One source has both a removed and a surviving target at the same binding.
    let graph = format!("{SOURCES}block sink = CDL.Reals.Abs\nout z : Real\n");
    let doc = wiring(
        &graph,
        &[("sink", "have")],
        &[("first.y", "z"), ("first.y", "sink.u")],
    );
    let model = imported(&doc.bytes());
    let bytes = emit(&model, &EmitOptions::new()).unwrap();
    assert_eq!(declarations(&bytes), declarations(&doc.bytes()));
    assert_eq!(outcome(&bytes), outcome(&doc.bytes()));
    assert!(validate(&model).is_empty());
}

#[test]
fn dropped_edge_refusals_and_warnings_keep_the_direct_code_and_authored_subject() {
    use DiagnosticSeverity::{Error, Warning};
    let constant = "block src = CDL.Reals.Sources.Constant(k = 1.0)\nblock keep = CDL.Reals.Sources.Constant(k = 0.0)\n";
    for (extra, owner, edge, code, raw, authored, severity) in [
        (
            "out y : Real\n",
            "src",
            Some(("src.y", "y")),
            "inactive-conditional-node",
            "y",
            "y",
            Error,
        ),
        (
            "out y : Real\n",
            "src",
            None,
            "undriven-boundary-output",
            "y",
            "y",
            Warning,
        ),
        (
            "block sink = CDL.Reals.Abs\n",
            "src",
            Some(("src.y", "sink.u")),
            "single-assignment",
            "sink.u",
            "connection[0]",
            Error,
        ),
        (
            "block sink = CDL.Reals.Abs\nin u : Real\n",
            "sink",
            Some(("u", "sink.u")),
            "unused-boundary-input",
            "u",
            "u",
            Warning,
        ),
        (
            "block sink = CDL.Logical.Not\n",
            "sink",
            Some(("src.y", "sink.u")),
            "type-mismatch",
            "src.y",
            "connection[0]",
            Error,
        ),
    ] {
        let graph = format!("{constant}{extra}");
        let doc = wiring(&graph, &[(owner, "have")], edge.as_slice());
        let expected = outcome(&doc.bytes());
        assert_eq!(expected.0.is_some(), severity == Warning, "{code}");
        assert_diagnostic(
            &expected.1,
            code,
            &format!("{}.{raw}", doc.root()),
            severity,
        );
        let model = imported(&doc.bytes());
        for again in [
            parse_text(&print_text(&model).unwrap()).unwrap(),
            from_wire_str(&to_wire_string(&model).unwrap()).unwrap(),
        ] {
            assert_eq!(
                outcome(&emit(&again, &EmitOptions::new()).unwrap()),
                expected,
                "{code}"
            );
            let findings = validate(&again);
            assert_eq!(codes(&findings), [(code, authored.into())]);
            assert_eq!(
                (findings[0].origin, findings[0].severity),
                (Origin::Engine, Severity::Error)
            );
        }
    }
}

#[test]
fn dropped_edges_still_require_a_resolved_target_of_the_right_direction() {
    for (extra, owner, target, raw, engine_code, author_code) in [
        (
            "block sink = CDL.Reals.Abs\n",
            "sink",
            "sink.y",
            "first.y",
            "direction-mismatch",
            "unknown-port",
        ),
        (
            "",
            "first",
            "missing.u",
            "missing.u",
            "unresolved-reference",
            "unknown-target",
        ),
    ] {
        let graph = format!("{SOURCES}{extra}");
        let doc = wiring(&graph, &[(owner, "have")], &[("first.y", target)]);
        let (id, keys) = outcome(&doc.bytes());
        assert!(id.is_none());
        assert_diagnostic(
            &keys,
            engine_code,
            &format!("{}.{raw}", doc.root()),
            DiagnosticSeverity::Error,
        );
        let mut model = parse_text(&format!("{CHOICE}{graph}first.y -> {target}\n")).unwrap();
        model
            .blocks
            .iter_mut()
            .find(|b| b.name.as_str() == owner)
            .unwrap()
            .guard = Some("have".into());
        assert_eq!(
            codes(&validate_author_side(&model)),
            [(author_code, "connection[0]".into())]
        );
    }
}

#[test]
fn guard_grammar_and_declared_types_agree_with_the_engine_at_the_guarded_subject() {
    let graph = "param coil : HeatingCoil = HeatingCoil.WaterBased\nparam n : Integer = 1\nparam x : Real = 1.0\nblock src = CDL.Reals.Sources.Constant(k = 1.0)\n";
    let prefix = "Buildings.Controls.OBC.ASHRAE.G36.Types.";
    for (author, cxf, engine_code) in [
        (
            "missing",
            "missing".into(),
            "conditional-guard-unknown-parameter",
        ),
        ("coil", "coil".into(), "conditional-guard-unsupported"),
        ("(have", "(have".into(), "conditional-guard-unsupported"),
        ("have)", "have)".into(), "conditional-guard-unsupported"),
        ("()", "()".into(), "conditional-guard-unsupported"),
        ("n", "n".into(), "conditional-guard-unsupported"),
        ("!n", "not n".into(), "conditional-guard-unsupported"),
        ("x", "x".into(), "conditional-guard-unsupported"),
        ("!x", "not x".into(), "conditional-guard-unsupported"),
        (
            "have + 1",
            "have + 1".into(),
            "conditional-guard-unsupported",
        ),
        (
            "coil == CoolingCoil.WaterBased",
            format!("coil == {prefix}CoolingCoil.WaterBased"),
            "conditional-guard-unsupported",
        ),
        (
            "coil == HeatingCoil.Unknown",
            format!("coil == {prefix}HeatingCoil.Unknown"),
            "unknown-enum-literal",
        ),
    ] {
        let doc = wiring(graph, &[("src", &cxf)], &[]);
        let (id, keys) = outcome(&doc.bytes());
        assert!(id.is_none());
        assert_diagnostic(
            &keys,
            engine_code,
            &format!("{}.src", doc.root()),
            DiagnosticSeverity::Error,
        );
        let model =
            parse_text(&format!("{CHOICE}{} @if \"{author}\"\n", graph.trim_end())).unwrap();
        assert_eq!(
            codes(&validate_author_side(&model)),
            [("invalid-guard", "src".into())]
        );
        assert!(matches!(
            emit(&model, &EmitOptions::new()),
            Err(EmitError::Invalid { .. })
        ));
    }
    let doc = wiring(
        graph,
        &[(
            "src",
            &format!("not\t(have) and ((coil) <> ({prefix}HeatingCoil.Electric))"),
        )],
        &[],
    );
    let model = imported(&doc.bytes());
    assert_eq!(
        model.blocks[0].guard.as_deref(),
        Some("!(have) and ((coil) != (HeatingCoil.Electric))")
    );
    let expected = outcome(&doc.bytes());
    assert!(
        expected.0.is_some() && expected.1.is_empty(),
        "{expected:?}"
    );
    assert_eq!(
        outcome(&emit(&model, &EmitOptions::new()).unwrap()),
        expected
    );
}
