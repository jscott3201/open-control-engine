//! A `Stage` at `holdDuration = 0` loads with the `stage-zero-hold` warning (issue #879), at the
//! facade: through both load entry points, once for each such instance and named by its
//! flattened path however deep it sits, for the hold as grounded (a literal of any spelling of
//! zero, or a binding that evaluates to it), and with no effect on what the model does.
//!
//! The validator's own cases (every stage count, the positive holds, the refused ones, the
//! order beside other warnings, the budget) are in `oce-validate`'s
//! `rules/stage_hold_tests.rs`. The outputs pinned here are those OpenModelica running the
//! pinned `Stage.mo` gives on the same trace (`oce-conformance`'s `open_modelica_stage.rs`,
//! `top_latch`; `oce-vocab`'s `engine_agreement.rs`).

use oce_api::{DiagCode, DiagnosticSeverity, DiagnosticStage, DiagnosticSubject, Engine, Value};
use oce_diag::Severity;
use serde_json::{Value as Json, json};

use crate::parameter_documents::{Param, Shape, declared, document as one_block, typed, value};

const NESTED: &str = "http://example.org#M.ahu.cooling.sta";
const TOP: &str = "http://example.org#M.fan";

fn id(local: &str) -> String {
    format!("http://example.org#M.{local}")
}

/// Root `M`: its input `u` drives the `Stage` `ahu.cooling.sta`, two composites down, whose
/// output reaches the root output `y1` through both composites' outputs, and the `Stage` `fan`
/// at the root, whose output is `y2`. Both have `n = 2`; their holds are `nested_hold` and
/// `top_hold`, written as `S231:value` as given.
fn document(nested_hold: Json, top_hold: Json) -> Vec<u8> {
    let reference = |local: &str| json!({ "@id": id(local) });
    let port = |local: &str, kind: &str, to: &[&str]| {
        let mut node = json!({ "@id": id(local), "@type": format!("S231:{kind}") });
        if !to.is_empty() {
            node["S231:isConnectedTo"] = Json::Array(to.iter().map(|to| reference(to)).collect());
        }
        node
    };
    let stage = |local: &str, hold: Json, to: &str| {
        [
            json!({
                "@id": id(local),
                "@type": "http://example.org#Buildings.Controls.OBC.CDL.Integers.Stage",
                "S231:hasParameter": [
                    reference(&format!("{local}.n")),
                    reference(&format!("{local}.holdDuration"))
                ],
                "S231:hasInput": reference(&format!("{local}.u")),
                "S231:hasOutput": reference(&format!("{local}.y"))
            }),
            json!({ "@id": id(&format!("{local}.n")), "S231:value": 2 }),
            json!({ "@id": id(&format!("{local}.holdDuration")), "S231:value": hold }),
            port(&format!("{local}.u"), "RealInput", &[]),
            port(&format!("{local}.y"), "IntegerOutput", &[to]),
        ]
    };
    let composite = |local: &str, child: &str| {
        json!({
            "@id": id(local),
            "@type": format!("http://example.org#Vendor.{local}"),
            "S231:containsBlock": reference(child),
            "S231:hasInput": reference(&format!("{local}.u")),
            "S231:hasOutput": reference(&format!("{local}.y"))
        })
    };
    let mut graph = vec![
        json!({
            "@id": "http://example.org#M",
            "@type": "S231:Block",
            "S231:containsBlock": [reference("ahu"), reference("fan")],
            "S231:hasInput": reference("u"),
            "S231:hasOutput": [reference("y1"), reference("y2")]
        }),
        port("u", "RealInput", &["ahu.u", "fan.u"]),
        port("y1", "IntegerOutput", &[]),
        port("y2", "IntegerOutput", &[]),
        composite("ahu", "ahu.cooling"),
        port("ahu.u", "RealInput", &["ahu.cooling.u"]),
        port("ahu.y", "IntegerOutput", &["y1"]),
        composite("ahu.cooling", "ahu.cooling.sta"),
        port("ahu.cooling.u", "RealInput", &["ahu.cooling.sta.u"]),
        port("ahu.cooling.y", "IntegerOutput", &["ahu.y"]),
    ];
    graph.extend(stage("ahu.cooling.sta", nested_hold, "ahu.cooling.y"));
    graph.extend(stage("fan", top_hold, "y2"));
    let doc = json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": graph
    });
    serde_json::to_vec(&doc).expect("serialize")
}

/// `(code, severity, subject)` of each load warning of `bytes`, through `load_cxf`, checked
/// equal to what `load_cxf_with_receipt` reports and to the loaded model's diagnostics.
fn warnings(bytes: &[u8]) -> Vec<(DiagCode, Severity, String)> {
    let (report, loaded) = Engine::new().load_cxf(bytes).expect("the document loads");
    assert_eq!(loaded.diagnostics, report.warnings);
    let (receipt, _) = Engine::new()
        .load_cxf_with_receipt(bytes)
        .expect("the document loads with a receipt");
    assert_eq!(receipt.report().warnings, report.warnings);
    report
        .warnings
        .iter()
        .map(|diag| {
            (
                diag.code,
                diag.severity,
                diag.subject.as_deref().unwrap_or("(none)").to_owned(),
            )
        })
        .collect()
}

fn latch(subject: &str) -> (DiagCode, Severity, String) {
    (
        DiagCode::StageZeroHold,
        Severity::Warning,
        subject.to_owned(),
    )
}

#[test]
fn both_entry_points_warn_once_for_each_zero_hold_instance_by_its_flattened_path() {
    let bytes = document(json!(0.0), json!(0.0));
    assert_eq!(warnings(&bytes), [latch(NESTED), latch(TOP)]);

    let (report, _) = Engine::new().load_cxf(&bytes).expect("loads");
    for diag in &report.warnings {
        assert!(
            diag.message.starts_with(
                "`holdDuration` on block `CDL.Integers.Stage` is 0, so `y` can latch for good"
            ),
            "{diag}"
        );
    }

    // The receipt places them at the validation stage, in its own machine order.
    let (receipt, _) = Engine::new().load_cxf_with_receipt(&bytes).expect("loads");
    let rows: Vec<_> = receipt
        .diagnostics()
        .records()
        .iter()
        .map(|record| {
            let key = record.key();
            (
                key.stage(),
                key.severity(),
                key.code().to_owned(),
                key.subject().clone(),
            )
        })
        .collect();
    let row = |subject: &str| {
        (
            DiagnosticStage::Validation,
            DiagnosticSeverity::Warning,
            "stage-zero-hold".to_owned(),
            DiagnosticSubject::Opaque(subject.to_owned()),
        )
    };
    assert_eq!(rows, [row(NESTED), row(TOP)]);
}

#[test]
fn only_the_instance_at_a_zero_hold_warns() {
    assert_eq!(warnings(&document(json!(0.0), json!(1.0))), [latch(NESTED)]);
    assert_eq!(warnings(&document(json!(5), json!(-0.0))), [latch(TOP)]);
    assert_eq!(warnings(&document(json!(1.0), json!(2))), []);
}

/// One `Stage` (`n = 2`) whose `holdDuration` is written `hold`, beside root parameters `root`.
fn one_stage(hold: &str, root: &[Param]) -> Vec<u8> {
    let shape = Shape {
        class: "CDL.Integers.Stage",
        output: "Integer",
        inputs: &[("u", "Real")],
    };
    one_block(
        &shape,
        &[value("n", "2"), value("holdDuration", hold)],
        root,
    )
    .into_bytes()
}

#[test]
fn the_hold_is_judged_as_grounded_whatever_its_spelling() {
    const BLOCK: &str = "http://example.org#S.blk";
    let zero_hold = [latch(BLOCK)];
    for (hold, root, expected) in [
        (typed("0.0", "double"), vec![], &zero_hold[..]),
        (typed("-0.0", "double"), vec![], &zero_hold[..]),
        // An Integer literal on this Real parameter is held as the Real of the same value.
        (typed("0", "integer"), vec![], &zero_hold[..]),
        ("0".to_owned(), vec![], &zero_hold[..]),
        ("-0.0".to_owned(), vec![], &zero_hold[..]),
        // A binding is judged by the value it grounds to, not by how it is written.
        (
            r#""2*p""#.to_owned(),
            vec![declared("p", "Real", "0")],
            &zero_hold[..],
        ),
        (
            r#""p - 1""#.to_owned(),
            vec![declared("p", "Real", "1")],
            &zero_hold[..],
        ),
        (
            r#""p""#.to_owned(),
            vec![declared("p", "Real", "1e-300")],
            &[][..],
        ),
        (typed("4.9e-324", "double"), vec![], &[][..]),
        (typed("1", "integer"), vec![], &[][..]),
    ] {
        assert_eq!(warnings(&one_stage(&hold, &root)), expected, "{hold}");
    }
}

/// `y1` and `y2` after one frame at `time` with the root input at `u`.
fn frame(engine: &mut Engine, time: f64, u: f64) -> (i64, i64) {
    let input = id("u");
    let prepared = engine
        .prepare_frame(time, &[(input.as_str(), Value::Real(u))])
        .expect("the frame prepares");
    let done = engine.execute_frame(prepared).expect("the frame executes");
    let output = |name: &str| {
        let wanted = id(name);
        match done
            .outputs()
            .iter()
            .find(|(path, _)| *path == wanted)
            .map(|(_, value)| value)
        {
            Some(Value::Integer(y)) => *y,
            other => panic!("{name} at {time}: {other:?}"),
        }
    };
    (output("y1"), output("y2"))
}

/// `y1` and `y2` at one frame a second on `u`, from an engine loaded by `load_cxf`, checked
/// equal frame by frame to one loaded by `load_cxf_with_receipt`.
fn run(bytes: &[u8], u: &[f64]) -> (Vec<i64>, Vec<i64>) {
    let mut plain = Engine::new();
    plain.load_cxf(bytes).expect("loads");
    let mut receipted = Engine::new();
    receipted.load_cxf_with_receipt(bytes).expect("loads");
    u.iter()
        .enumerate()
        .map(|(k, value)| {
            let outputs = frame(&mut plain, k as f64, *value);
            assert_eq!(
                frame(&mut receipted, k as f64, *value),
                outputs,
                "frame {k}"
            );
            outputs
        })
        .unzip()
}

#[test]
fn a_document_that_warns_runs_as_it_did_before_the_warning() {
    // `n = 2`; `u` reaches the top stage at 3 s, then is 0 from 5 s but for one frame at 10 s.
    let to_the_top = [
        0.0, 0.2, 0.2, 0.6, 0.6, 0.0, 0.0, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0,
    ];
    let (y1, y2) = run(&document(json!(0.0), json!(1.0)), &to_the_top);
    // At a zero hold the top stage is never left; at a hold of one frame `y` follows `u`.
    assert_eq!(y1, [0, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]);
    assert_eq!(y2, [0, 1, 1, 2, 2, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1]);

    // A start above `h`: at a zero hold `y` keeps `pre_y_start`, 0, at every frame; at a hold
    // of one frame it stages at the first expiry and follows `u` from then on.
    let start_high = [0.8, 0.8, 0.8, 0.2, 0.2, 0.8, 0.0, 0.8];
    let (y1, y2) = run(&document(json!(0.0), json!(1.0)), &start_high);
    assert_eq!(y1, [0; 8]);
    assert_eq!(y2, [0, 2, 2, 1, 1, 2, 1, 2]);
}
