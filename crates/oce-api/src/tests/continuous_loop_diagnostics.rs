//! Continuous-loop refusals (issue #1208) reach the load receipt as coded records.
//!
//! A feedback loop closed through an integrator's state is CDL-legal, so the refusal is an engine
//! coverage limit and its code, `continuous-loop`, is distinct from `algebraic-loop`. These tests
//! drive the public receipt path end to end from CXF: one record per listed member, subjects the
//! authored identities, messages bounded per member, the cycle recoverable from the records, and
//! the same loop through a `CDL.Discrete` block loading and running.

use serde_json::{Value as Json, json};

use super::algebraic_loop_diagnostics::{build_message, loop_order, refuse, render};
use super::event_documents::{Blk, Doc, iri, run};
use crate::{DiagnosticSeverity, DiagnosticStage, DiagnosticSubject, Engine, Value};

const CODE: &str = "continuous-loop";
const GOLDEN: &str = include_str!("fixtures/golden/continuous_loop.receipt.txt");
/// Upper bound on one record's message bytes beyond the next member's identity: the fixed cause
/// and remedy text (375 bytes) plus two counts of at most 20 decimal digits each.
const MESSAGE_OVERHEAD_BYTES: usize = 375 + 2 * 20;

fn integrator(name: &'static str) -> Blk {
    Blk {
        name,
        class: "Reals.IntegratorWithReset",
        params: vec![],
        ins: vec![
            ("u", "Real"),
            ("y_reset_in", "Real"),
            ("trigger", "Boolean"),
        ],
        outs: vec![("y", "Real")],
    }
}

fn single(
    name: &'static str,
    class: &'static str,
    params: Vec<(&'static str, &'static str, &'static str)>,
) -> Blk {
    Blk {
        name,
        class,
        params,
        ins: vec![("u", "Real")],
        outs: vec![("y", "Real")],
    }
}

fn gain(name: &'static str) -> Blk {
    single(
        name,
        "Reals.MultiplyByParameter",
        vec![("k", "Real", "-0.5")],
    )
}

/// `i.y → g.u`, `g.y → i.u`, with `breaker` between `g.y` and `i.u` when given. The reset inputs
/// are boundary inputs `yr` and `trg`; `i.y` is the boundary output `y`.
fn integrator_loop(breaker: Option<Blk>) -> Doc {
    let mut doc = Doc {
        blocks: vec![integrator("i"), gain("g")],
        inputs: vec![
            ("yr", "Real", vec!["i.y_reset_in"]),
            ("trg", "Boolean", vec!["i.trigger"]),
        ],
        outputs: vec![("y", "Real")],
        wires: vec![("i.y", "g.u"), ("i.y", "y")],
    };
    match breaker {
        Some(block) => {
            let (into, from) = match block.name {
                "ud" => ("ud.u", "ud.y"),
                "zoh" => ("zoh.u", "zoh.y"),
                other => panic!("no breaker named {other}"),
            };
            doc.blocks.push(block);
            doc.wires.extend([("g.y", into), (from, "i.u")]);
        }
        None => doc.wires.push(("g.y", "i.u")),
    }
    doc
}

#[test]
fn an_integrator_fed_back_through_a_gain_is_refused_with_one_record_per_member() {
    let failure = refuse(&integrator_loop(None).bytes());
    assert_eq!(failure.stage(), DiagnosticStage::Schedule);
    let records = failure.diagnostics().records();
    assert_eq!(records.len(), 4, "{records:?}");
    for record in records {
        assert_eq!(record.key().code(), CODE);
        assert_eq!(record.key().stage(), DiagnosticStage::Schedule);
        assert_eq!(record.key().severity(), DiagnosticSeverity::Error);
    }
    // In cycle order from the integrator's input: its state edge, then back through the gain.
    assert_eq!(
        loop_order(failure.diagnostics(), CODE),
        ["i.u", "i.y", "g.u", "g.y"].map(iri)
    );
    assert_eq!(render(failure.diagnostics()), GOLDEN);
    let message = build_message(&failure);
    assert!(
        message.starts_with("continuous loop detected: a cycle of 4 connector(s)"),
        "{message}"
    );
    assert!(
        message.contains(&format!("[\"{}\"]", iri("i"))),
        "{message}"
    );
}

#[test]
fn the_same_loop_through_a_unit_delay_or_a_zero_order_hold_loads_and_runs() {
    let period = || vec![("samplePeriod", "Real", "1")];
    for breaker in [
        single("ud", "Discrete.UnitDelay", period()),
        single("zoh", "Discrete.ZeroOrderHold", period()),
    ] {
        let name = breaker.name;
        let doc = integrator_loop(Some(breaker));
        assert!(
            Engine::new().load_cxf_with_receipt(&doc.bytes()).is_ok(),
            "{name}: the sampled loop loads"
        );
        let frames: Vec<_> = (0..4)
            .map(|_| vec![("yr", Value::Real(0.0)), ("trg", Value::Boolean(false))])
            .collect();
        for (frame, out) in run(&doc, &frames).iter().enumerate() {
            assert!(
                out.as_real().is_ok_and(f64::is_finite),
                "{name} frame {frame}: {out:?}"
            );
        }
    }
}

/// A composite `sub` holding the integrator and a gain, with the loop closed outside it through a
/// second gain, `neg`: `sub.y → neg.u`, `neg.y → sub.u`. The check runs on the flattened graph.
fn nested_loop() -> Vec<u8> {
    let p = |local: &str| format!("http://example.org#nest.{local}");
    let id = |local: &str| json!({ "@id": p(local) });
    let cdl = |class: &str| format!("http://example.org#Buildings.Controls.OBC.CDL.{class}");
    let port = |local: &str, kind: &str, to: &[&str]| -> Json {
        let data = kind.trim_end_matches("Input").trim_end_matches("Output");
        let mut node = json!({
            "@id": p(local),
            "@type": format!("S231:{kind}"),
            "S231:isOfDataType": { "@id": format!("S231:{data}") },
        });
        if !to.is_empty() {
            node["S231:isConnectedTo"] = Json::Array(to.iter().map(|t| id(t)).collect());
        }
        node
    };
    let graph = vec![
        json!({
            "@id": "http://example.org#nest",
            "@type": "S231:Block",
            "S231:containsBlock": [id("sub"), id("neg")],
            "S231:hasInput": [id("yr"), id("trg")],
            "S231:hasOutput": id("y"),
        }),
        port("yr", "RealInput", &["sub.int.y_reset_in"]),
        port("trg", "BooleanInput", &["sub.int.trigger"]),
        port("y", "RealOutput", &[]),
        json!({
            "@id": p("sub"),
            "@type": "http://example.org#Example.Inner",
            "S231:label": "sub",
            "S231:containsBlock": [id("sub.int"), id("sub.gai")],
            "S231:hasInput": id("sub.u"),
            "S231:hasOutput": id("sub.y"),
        }),
        port("sub.u", "RealInput", &["sub.gai.u"]),
        port("sub.y", "RealOutput", &["neg.u", "y"]),
        json!({
            "@id": p("neg"),
            "@type": cdl("Reals.MultiplyByParameter"),
            "S231:label": "neg",
            "S231:hasParameter": id("neg.k"),
            "S231:hasInput": id("neg.u"),
            "S231:hasOutput": id("neg.y"),
        }),
        json!({
            "@id": p("neg.k"),
            "S231:value": { "@value": "-1.0", "@type": "http://www.w3.org/2001/XMLSchema#double" },
        }),
        port("neg.u", "RealInput", &[]),
        port("neg.y", "RealOutput", &["sub.u"]),
        json!({
            "@id": p("sub.int"),
            "@type": cdl("Reals.IntegratorWithReset"),
            "S231:label": "int",
            "S231:hasInput": [id("sub.int.u"), id("sub.int.y_reset_in"), id("sub.int.trigger")],
            "S231:hasOutput": id("sub.int.y"),
        }),
        port("sub.int.u", "RealInput", &[]),
        port("sub.int.y_reset_in", "RealInput", &[]),
        port("sub.int.trigger", "BooleanInput", &[]),
        port("sub.int.y", "RealOutput", &["sub.y"]),
        json!({
            "@id": p("sub.gai"),
            "@type": cdl("Reals.MultiplyByParameter"),
            "S231:label": "gai",
            "S231:hasParameter": id("sub.gai.k"),
            "S231:hasInput": id("sub.gai.u"),
            "S231:hasOutput": id("sub.gai.y"),
        }),
        json!({
            "@id": p("sub.gai.k"),
            "S231:value": { "@value": "-0.5", "@type": "http://www.w3.org/2001/XMLSchema#double" },
        }),
        port("sub.gai.u", "RealInput", &[]),
        port("sub.gai.y", "RealOutput", &["sub.int.u"]),
    ];
    serde_json::to_vec(&json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": graph,
    }))
    .expect("serialize document")
}

#[test]
fn a_loop_closed_outside_the_composite_that_holds_the_integrator_is_refused() {
    let failure = refuse(&nested_loop());
    assert_eq!(
        failure.stage(),
        DiagnosticStage::Schedule,
        "{:?} {:?}",
        failure.error(),
        failure.diagnostics()
    );
    let members = loop_order(failure.diagnostics(), CODE);
    let p = |local: &str| format!("http://example.org#nest.{local}");
    assert_eq!(members.first(), Some(&p("sub.int.u")), "{members:?}");
    assert_eq!(members.get(1), Some(&p("sub.int.y")), "{members:?}");
    for member in ["neg.u", "neg.y", "sub.gai.u", "sub.gai.y"] {
        assert!(members.contains(&p(member)), "{member} not in {members:?}");
    }
    assert!(
        build_message(&failure).contains(&format!("[\"{}\"]", p("sub.int"))),
        "{}",
        build_message(&failure)
    );
}

/// `n` integrator-and-gain pairs in one ring; every integrator's reset inputs on the boundary.
fn ring(n: usize) -> Vec<u8> {
    let name = |prefix: &str, k: usize| -> &'static str { format!("{prefix}{k}").leak() };
    let port =
        |block: &'static str, port: &str| -> &'static str { format!("{block}.{port}").leak() };
    let mut doc = Doc {
        inputs: vec![("yr", "Real", Vec::new()), ("trg", "Boolean", Vec::new())],
        outputs: vec![("y", "Real")],
        ..Doc::default()
    };
    for k in 0..n {
        let (i, g) = (name("i", k), name("g", k));
        doc.blocks.push(integrator(i));
        doc.blocks.push(gain(g));
        doc.inputs[0].2.push(port(i, "y_reset_in"));
        doc.inputs[1].2.push(port(i, "trigger"));
        doc.wires.push((port(i, "y"), port(g, "u")));
        doc.wires
            .push((port(g, "y"), port(name("i", (k + 1) % n), "u")));
    }
    doc.wires.push(("i0.y", "y"));
    doc.bytes()
}

#[test]
fn a_long_loop_lists_its_first_members_and_counts_the_whole_cycle() {
    let n = 50;
    let failure = refuse(&ring(n));
    let records = failure.diagnostics().records();
    assert_eq!(
        records.len(),
        oce_graph::MAX_CONTINUOUS_LOOP_MEMBERS,
        "{records:?}"
    );
    let mut positions = Vec::new();
    for record in records {
        assert_eq!(record.key().code(), CODE);
        let DiagnosticSubject::Opaque(subject) = record.key().subject() else {
            panic!("a continuous-loop record names a member: {record:?}")
        };
        let message = record.message();
        let (head, tail) = message.split_once("; next member: ").expect("next member");
        let (position, count) = head
            .strip_prefix("continuous loop member ")
            .and_then(|counts| counts.split_once(" of "))
            .expect("position of count");
        assert_eq!(count, (4 * n).to_string(), "the whole cycle's length");
        let position: usize = position.parse().unwrap();
        let (next, _) = tail.split_once(". The ").expect("next member clause");
        assert!(
            message.len() <= MESSAGE_OVERHEAD_BYTES + next.len(),
            "{} bytes: {message}",
            message.len()
        );
        positions.push((position, subject.clone(), next.to_owned()));
    }
    positions.sort();
    assert_eq!(positions[0].1, iri("i0.u"));
    assert_eq!(positions[1].1, iri("i0.y"));
    for pair in positions.windows(2) {
        assert_eq!(
            pair[0].2, pair[1].1,
            "each record names the next listed member"
        );
    }
    let last = positions.last().unwrap();
    assert_eq!(last.0, oce_graph::MAX_CONTINUOUS_LOOP_MEMBERS);
    assert_eq!(last.2, "not listed");
}

#[test]
fn repeated_refusals_produce_identical_records() {
    for bytes in [integrator_loop(None).bytes(), nested_loop(), ring(12)] {
        let first = render(refuse(&bytes).diagnostics());
        let again = render(refuse(&bytes).diagnostics());
        assert_eq!(first, again);
    }
}
