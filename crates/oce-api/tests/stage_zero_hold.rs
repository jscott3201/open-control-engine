//! A `Stage` at `holdDuration = 0` loads with the `stage-zero-hold` warning (issue #879), at the
//! facade: through both load entry points, once for each such instance and named by its
//! flattened path however deep it sits (one composite class instantiated twice warns twice, in
//! an order the document's node order does not move), for the hold as grounded (a literal of any
//! spelling of zero, or a binding that evaluates to it), and with no effect on what the model
//! does. A hold that does not ground, and a `Stage` written as an instance array, are refused
//! with their own code and no warning.
//!
//! The validator's own cases (every stage count, the positive holds, the refused ones, the
//! order beside other warnings, the budget) are in `oce-validate`'s
//! `rules/stage_hold_tests.rs`. The outputs pinned here are those OpenModelica running the
//! pinned `Stage.mo` gives on the same trace (`oce-conformance`'s `open_modelica_stage.rs`,
//! `top_latch`; `oce-vocab`'s `engine_agreement.rs`).

use oce_api::{DiagCode, DiagnosticSeverity, DiagnosticStage, DiagnosticSubject, Engine, Value};
use oce_diag::Severity;
use serde_json::{Value as Json, json};

use crate::parameter_documents::{
    Param, Shape, declared, document as one_block, refusal_codes, typed, value,
};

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
        output: ("y", "Integer"),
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

/// Root `M` holding two instances, `a` and `b`, of one composite class `Vendor.Loop`, each a
/// `Stage` `sta` (`n = 2`, `holdDuration = 0`) between the composite's `u` and `y`; the root's
/// `u` drives both, and each drives a root output of its own. `contains` is the root's
/// `S231:containsBlock` order; `reversed` writes the `@graph` nodes in the opposite order.
fn one_class_twice(contains: [&str; 2], reversed: bool) -> Vec<u8> {
    let reference = |local: &str| json!({ "@id": id(local) });
    let port = |local: &str, kind: &str, to: &[String]| {
        let mut node = json!({ "@id": id(local), "@type": format!("S231:{kind}") });
        if !to.is_empty() {
            node["S231:isConnectedTo"] = to.iter().map(|to| reference(to)).collect();
        }
        node
    };
    let mut graph = vec![
        json!({
            "@id": "http://example.org#M",
            "@type": "S231:Block",
            "S231:containsBlock": contains.map(reference),
            "S231:hasInput": reference("u"),
            "S231:hasOutput": [reference("ya"), reference("yb")]
        }),
        port("u", "RealInput", &["a.u".to_owned(), "b.u".to_owned()]),
    ];
    for instance in ["a", "b"] {
        let sta = format!("{instance}.sta");
        graph.extend([
            json!({
                "@id": id(instance),
                "@type": "http://example.org#Vendor.Loop",
                "S231:containsBlock": reference(&sta),
                "S231:hasInput": reference(&format!("{instance}.u")),
                "S231:hasOutput": reference(&format!("{instance}.y"))
            }),
            port(&format!("{instance}.u"), "RealInput", &[format!("{sta}.u")]),
            port(
                &format!("{instance}.y"),
                "IntegerOutput",
                &[format!("y{instance}")],
            ),
            port(&format!("y{instance}"), "IntegerOutput", &[]),
            json!({
                "@id": id(&sta),
                "@type": "http://example.org#Buildings.Controls.OBC.CDL.Integers.Stage",
                "S231:hasParameter": [
                    reference(&format!("{sta}.n")),
                    reference(&format!("{sta}.holdDuration"))
                ],
                "S231:hasInput": reference(&format!("{sta}.u")),
                "S231:hasOutput": reference(&format!("{sta}.y"))
            }),
            json!({ "@id": id(&format!("{sta}.n")), "S231:value": 2 }),
            json!({ "@id": id(&format!("{sta}.holdDuration")), "S231:value": 0.0 }),
            port(&format!("{sta}.u"), "RealInput", &[]),
            port(
                &format!("{sta}.y"),
                "IntegerOutput",
                &[format!("{instance}.y")],
            ),
        ]);
    }
    if reversed {
        graph.reverse();
    }
    let doc = json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": graph
    });
    serde_json::to_vec(&doc).expect("serialize")
}

#[test]
fn one_composite_class_instantiated_twice_warns_once_per_instance_in_a_stable_order() {
    // CXF writes a composite's body once per instance, so each instance's `Stage` is its own
    // block with its own flattened path, and each warns.
    let expected = [latch(&id("a.sta")), latch(&id("b.sta"))];
    for contains in [["a", "b"], ["b", "a"]] {
        for reversed in [false, true] {
            assert_eq!(
                warnings(&one_class_twice(contains, reversed)),
                expected,
                "{contains:?}, reversed {reversed}"
            );
        }
    }
}

#[test]
fn a_hold_that_cannot_be_grounded_is_refused_without_the_warning() {
    // Grounding refuses the document before the parameter pass runs, so the refusal carries
    // the grounding code alone, even for a binding that would have been 0 (`0 * q`).
    let refused = |hold: &str, root: &[Param]| {
        refusal_codes(&String::from_utf8(one_stage(hold, root)).expect("UTF-8"))
    };
    let zero_p = [declared("p", "Real", "0")];
    for (hold, root) in [
        // A binding that does not evaluate: an unknown name, or no expression at all.
        (r#""q""#, &[][..]),
        (r#""0 * q""#, &[][..]),
        (r#""p * ""#, &zero_p[..]),
        // A value that is no scalar.
        ("null", &[][..]),
        ("[0]", &[][..]),
        ("[0.0, 0.0]", &[][..]),
    ] {
        assert_eq!(refused(hold, root), ["grounding-failed"], "{hold}");
    }
    // A binding that evaluates through a non-finite intermediate is refused as such.
    assert_eq!(refused(r#""p / 0""#, &zero_p), ["non-finite-parameter"]);
}

#[test]
fn an_array_of_stages_is_refused_without_the_warning() {
    // A block-instance array is outside the CXF subset (`composite/array-instance`): the
    // instance is refused before any parameter is read, so a zero hold on it raises nothing.
    let mut doc: Json = serde_json::from_slice(&document(json!(0.0), json!(1.0))).expect("JSON");
    let nested = doc["@graph"]
        .as_array_mut()
        .expect("the graph")
        .iter_mut()
        .find(|node| node["@id"] == NESTED)
        .expect("the nested Stage");
    nested["S231:isArray"] = json!(true);
    let doc = serde_json::to_string(&doc).expect("serialize");
    assert_eq!(refusal_codes(&doc), ["non-subset-construct"]);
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
    let mut plain = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = plain.load_cxf(bytes).expect("loads");
    let mut receipted = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = receipted.load_cxf_with_receipt(bytes).expect("loads");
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

/// The length of each instance IRI of [`dense_stages`], as expanded: the warning's subject.
const DENSE_IRI_BYTES: usize = 70;

/// The warning's message length in bytes: the `oce-validate` rule's text.
const MESSAGE_BYTES: usize = 315;

/// `count` zero-hold `Stage`s (`n = 2`) in as few document bytes and nodes as the reader admits:
/// three nodes each (the block and its two ports, which the class requires), the two parameter
/// nodes listed by every instance, ports named apart from their block, and each instance IRI
/// written twice (its node and the root's listing) as a token under one `@context` prefix that
/// expands it to [`DENSE_IRI_BYTES`].
fn dense_stages(count: usize) -> Vec<u8> {
    let base = format!("urn:{}", "x".repeat(DENSE_IRI_BYTES - 4 - 6));
    let block = |k: usize| format!("b:{k:06}");
    let port = |k: usize, name: &str| format!("urn:{k:05}.{name}");
    let mut graph = vec![
        json!({
            "@id": "urn:m",
            "@type": "S231:Block",
            "S231:containsBlock": (0..count).map(|k| json!({ "@id": block(k) })).collect::<Json>(),
            "S231:hasInput": { "@id": "urn:m.u" }
        }),
        json!({
            "@id": "urn:m.u",
            "@type": "S231:RealInput",
            "S231:isConnectedTo": (0..count).map(|k| json!({ "@id": port(k, "u") })).collect::<Json>()
        }),
        json!({ "@id": "urn:p.n", "S231:value": 2 }),
        json!({ "@id": "urn:p.holdDuration", "S231:value": 0.0 }),
    ];
    for k in 0..count {
        graph.push(json!({
            "@id": block(k),
            "@type": "e:Stage",
            "S231:hasParameter": [{ "@id": "urn:p.n" }, { "@id": "urn:p.holdDuration" }],
            "S231:hasInput": { "@id": port(k, "u") },
            "S231:hasOutput": { "@id": port(k, "y") }
        }));
        graph.push(json!({ "@id": port(k, "u"), "@type": "S231:RealInput" }));
        graph.push(json!({ "@id": port(k, "y"), "@type": "S231:IntegerOutput" }));
    }
    let doc = json!({
        "@context": {
            "S231": "http://data.ashrae.org/S231#",
            "b": base,
            "e": "http://example.org#Buildings.Controls.OBC.CDL.Integers."
        },
        "@graph": graph
    });
    serde_json::to_vec(&doc).expect("serialize")
}

#[test]
fn a_document_with_one_zero_hold_too_many_is_refused_at_the_diagnostic_budget() {
    // Each warning takes its message and its subject of the validator's 8 MiB list:
    // 21,788 of them take 8,388,380 bytes, and the 21,789th does not fit. At three nodes an
    // instance, 21,844 fit the document's 65,536 nodes; at this shape a shorter IRI needs more
    // instances than that to reach the budget, so 70 bytes is the shortest subject that does.
    const BUDGET: usize = 8 * 1024 * 1024;
    let fitting = BUDGET / (MESSAGE_BYTES + DENSE_IRI_BYTES);
    assert_eq!(fitting, 21_788);
    assert!(3 * (fitting + 1) + 4 <= 1 << 16);

    let (report, _) = Engine::new().load_cxf(&dense_stages(3)).expect("loads");
    assert_eq!(
        report.warnings.iter().map(|w| w.code).collect::<Vec<_>>(),
        [DiagCode::StageZeroHold; 3]
    );
    assert!(
        report
            .warnings
            .iter()
            .all(|w| w.message.len() == MESSAGE_BYTES
                && w.subject.as_deref().map(str::len) == Some(DENSE_IRI_BYTES))
    );
    let refusal = |count: usize| match Engine::new().load_cxf(&dense_stages(count)) {
        Ok(_) => panic!("{count} instances load"),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diag| (diag.code, diag.message.clone()))
            .collect::<Vec<_>>(),
    };
    // One past: the list's own refusal, naming the first warning it could not hold.
    let over = refusal(fitting + 1);
    assert_eq!(over.len(), 1, "{over:?}");
    assert_eq!(over[0].0, DiagCode::ResourceLimitExceeded);
    assert!(
        over[0].1.starts_with(
            "1 more diagnostic(s) are not listed, the first of them `stage-zero-hold` on `urn:xxx"
        ),
        "{}",
        over[0].1
    );
    // At the count: every warning fits, the validator passes, and a later bound refuses the
    // model instead, the 4 MiB of its canonical encoding. So this document loads at neither
    // count: either way the load ends in a typed refusal.
    let under = refusal(fitting);
    assert_eq!(under.len(), 1, "{under:?}");
    assert_eq!(under[0].0, DiagCode::ResourceLimitExceeded);
    assert!(
        under[0]
            .1
            .starts_with("the model's canonical encoding, which its content id hashes"),
        "{}",
        under[0].1
    );
}
