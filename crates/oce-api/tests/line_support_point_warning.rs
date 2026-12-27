//! `CDL.Reals.Line`'s support-point warning through the facade and the checked blob entry
//! (issue #767).
//!
//! Analytical oracle: the pinned Buildings `Reals/Line.mo`, lines 35-39, asserts `x2 > x1` at
//! warning level when `limitBelow or limitAbove`. Every expected warning below is derived from
//! that condition by hand; none is engine output read back. Three Lines share five boundary
//! inputs: `lin` with both limits at their default (on), `above` with only `limitAbove` on, and
//! `free` with both off. A frame whose support points do not increase warns once for each of the
//! first two and never for `free`. Checked execution refuses a frame whose line arithmetic leaves
//! the finite numbers (equal points always; a falling order when its run or slope overflows),
//! discarding the warnings it raised, and refuses a NaN or infinite support point at the boundary
//! before any Line runs; reference execution keeps every warning. A last test adds an `Assert`
//! and checks that a frame where every emitter fires fills the shared reservation exactly.

use oce_api::{
    Engine, ExecutionMode, NonFiniteInputPolicy, NumericExpression, NumericKind, NumericOrigin,
    NumericPass, NumericSite, OcError, RuntimeWarningCode, Value,
};
use oce_blocks::Diagnostics;
use oce_graph::blob::CheckedExecutable;
use oce_graph::frame::CheckedFrameError;
use serde_json::{Value as Json, json};
use std::cell::RefCell;

const ROOT: &str = "urn:line";
const INPUTS: [&str; 5] = ["x1", "f1", "x2", "f2", "u"];
/// Each Line: its local name, its bound `limitBelow` and `limitAbove`, and its boundary output.
const LINES: [(&str, Option<bool>, Option<bool>, &str); 3] = [
    ("lin", None, None, "y"),
    ("above", Some(false), None, "yAbove"),
    ("free", Some(false), Some(false), "yFree"),
];
const MESSAGE: &str = "x2 must be bigger than x1";
const CLASS: &str = "CDL.Reals.Line";
const ASSERT_CLASS: &str = "CDL.Utilities.Assert";
const ALARM: &str = "freezestat tripped";

/// One warning as a host sees it: authored instance, code, message and the bits of its time.
type Seen = (String, RuntimeWarningCode, String, u64);

fn id(local: &str) -> String {
    format!("{ROOT}#{local}")
}

fn real_connector(iri: String, kind: &str, targets: Vec<String>) -> Json {
    let mut node = json!({"@id": iri, "@type": format!("S231:{kind}"),
        "S231:isOfDataType": {"@id": "S231:Real"}});
    if !targets.is_empty() {
        let targets: Vec<Json> = targets.into_iter().map(|t| json!({"@id": t})).collect();
        node["S231:isConnectedTo"] = Json::Array(targets);
    }
    node
}

/// The three-Line document, built here rather than tracked, so no CXF corpus census moves.
fn model() -> Vec<u8> {
    let mut graph = vec![json!({
        "@id": id("model"), "@type": "S231:Block",
        "S231:containsBlock": LINES.map(|(name, ..)| json!({"@id": id(name)})),
        "S231:hasInput": INPUTS.map(|input| json!({"@id": id(input)})),
        "S231:hasOutput": LINES.map(|(.., output)| json!({"@id": id(output)})),
    })];
    for input in INPUTS {
        let targets = LINES.map(|(name, ..)| id(&format!("{name}.{input}")));
        graph.push(real_connector(id(input), "RealInput", targets.to_vec()));
    }
    for (name, below, above, output) in LINES {
        let mut params = Vec::new();
        for (param, bound) in [("limitBelow", below), ("limitAbove", above)] {
            if let Some(on) = bound {
                let iri = id(&format!("{name}.{param}"));
                params.push(json!({"@id": iri}));
                graph.push(json!({"@id": iri, "@type": "S231:Parameter",
                    "S231:isOfDataType": {"@id": "S231:Boolean"}, "S231:value": on}));
            }
        }
        let port = |port: &str| id(&format!("{name}.{port}"));
        graph.push(json!({
            "@id": id(name),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Line",
            "S231:hasInput": INPUTS.map(|input| json!({"@id": port(input)})),
            "S231:hasOutput": {"@id": port("y")},
            "S231:hasParameter": params,
        }));
        for input in INPUTS {
            graph.push(real_connector(port(input), "RealInput", Vec::new()));
        }
        graph.push(real_connector(port("y"), "RealOutput", vec![id(output)]));
        graph.push(real_connector(id(output), "RealOutput", Vec::new()));
    }
    let doc = json!({"@context": {"S231": "http://data.ashrae.org/S231#"}, "@graph": graph});
    serde_json::to_vec(&doc).unwrap()
}

fn engine(mode: ExecutionMode, policy: NonFiniteInputPolicy) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    engine.set_non_finite_input_policy(policy);
    let (report, _) = engine
        .load_cxf(&model())
        .expect("the three-Line model loads");
    assert_eq!(report.block_count, 3);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    engine
}

/// The warnings a named frame and a slot frame each raise for `[x1, f1, x2, f2, u]` at `t`, after
/// checking that both paths agree on them and on the `y` output's bits.
fn frame(
    named: &mut Engine,
    slotted: &mut Engine,
    t: f64,
    x: [f64; 5],
) -> Result<Vec<Seen>, OcError> {
    let entries: Vec<_> = INPUTS
        .iter()
        .zip(x)
        .map(|(i, v)| (id(i), Value::Real(v)))
        .collect();
    let borrowed: Vec<_> = entries
        .iter()
        .map(|(p, v)| (p.as_str(), v.clone()))
        .collect();
    let by_name = named
        .prepare_frame(t, &borrowed)
        .and_then(|plan| named.execute_frame(plan))
        .map(|done| {
            let seen = done.diagnostics().iter().map(|w| {
                assert_eq!((w.block.as_str(), w.t.to_bits()), (CLASS, t.to_bits()));
                let path = done
                    .instance_path(w.block_index)
                    .expect("authored")
                    .to_owned();
                (path, w.code, w.message.clone(), w.t.to_bits())
            });
            let y = done
                .outputs()
                .iter()
                .find(|(p, _)| *p == id("y"))
                .unwrap()
                .1
                .clone();
            (seen.collect::<Vec<_>>(), y)
        });
    let slots = slotted.frame_slots().unwrap();
    let values: Vec<_> = slots
        .inputs()
        .iter()
        .map(|d| {
            entries
                .iter()
                .find(|(p, _)| *p == d.path)
                .unwrap()
                .1
                .clone()
        })
        .collect();
    let y_slot = slots.outputs().iter().position(|p| *p == id("y")).unwrap();
    let by_slot = slotted.execute_slots(&slots, t, &values).map(|done| {
        let seen = done.diagnostics().iter().map(|w| {
            let path = done
                .instance_path(w.block_index)
                .expect("authored")
                .to_owned();
            (path, w.code, w.message.clone(), w.t.to_bits())
        });
        (
            seen.collect::<Vec<_>>(),
            done.outputs().nth(y_slot).unwrap().clone(),
        )
    });
    match (by_name, by_slot) {
        (Ok((named, y)), Ok((slotted, y_slotted))) => {
            assert_eq!(named, slotted, "named and slot frames at {t}");
            assert!(y.bit_eq(&y_slotted), "{y:?} {y_slotted:?}");
            Ok(named)
        }
        (Err(named), Err(slotted)) => {
            assert_eq!(named.to_string(), slotted.to_string());
            Err(named)
        }
        (named, slotted) => panic!("the two paths disagree at {t}: {named:?} {slotted:?}"),
    }
}

/// The two warnings a non-increasing frame at `t` raises, sorted by instance.
fn both_checking_lines(t: f64) -> Vec<Seen> {
    ["above", "lin"]
        .map(|name| {
            (
                id(name),
                RuntimeWarningCode::LineSupportPointsNotIncreasing,
                MESSAGE.to_owned(),
                t.to_bits(),
            )
        })
        .to_vec()
}

/// `seen` in instance order: the warnings of one frame come in evaluation order, which this
/// test does not pin; the parity checks compare that order between paths.
fn sorted(mut seen: Vec<Seen>) -> Vec<Seen> {
    seen.sort_by(|a, b| a.0.cmp(&b.0));
    seen
}

/// Assert a refusal inside a Line's own arithmetic, at the expression spelled `expression`.
fn assert_line_refusal(error: &OcError, kind: NumericKind, expression: &str) {
    let OcError::Numeric { fault, .. } = error else {
        panic!("{error:?}")
    };
    assert_eq!(fault.kind, kind);
    let NumericOrigin::Block {
        class, pass, site, ..
    } = fault.origin
    else {
        panic!("{fault:?}")
    };
    assert_eq!((class, pass), (CLASS, NumericPass::Emit));
    let named = *NumericExpression::ALL
        .iter()
        .find(|e| e.as_str() == expression)
        .unwrap();
    assert_eq!(site, NumericSite::Expression(named));
}

#[test]
fn checked_frames_keep_the_warning_for_a_falling_order_and_refuse_equal_points() {
    let refuse = NonFiniteInputPolicy::Refuse;
    let (mut named, mut slotted) = (
        engine(ExecutionMode::Checked, refuse),
        engine(ExecutionMode::Checked, refuse),
    );
    let mut run = |t, x| frame(&mut named, &mut slotted, t, x);
    assert!(run(0.0, [2.0, 0.0, 6.0, 10.0, 3.0]).unwrap().is_empty());
    // A falling order has a finite slope: the frame is accepted and keeps both warnings.
    assert_eq!(
        sorted(run(1.0, [6.0, 0.0, 2.0, 10.0, 3.0]).unwrap()),
        both_checking_lines(1.0)
    );
    let after = run(2.0, [2.0, 0.0, 6.0, 10.0, 3.0]).unwrap();
    assert!(after.is_empty(), "no warning carries over: {after:?}");
    // Equal points, of either zero sign, divide by zero at the slope: refused, warnings dropped.
    let equal = run(3.0, [4.0, 0.0, 4.0, 10.0, 3.0]).unwrap_err();
    assert_line_refusal(&equal, NumericKind::PositiveInfinity, "slope");
    let signed = run(3.0, [0.0, 0.0, -0.0, 10.0, 3.0]).unwrap_err();
    assert_line_refusal(&signed, NumericKind::NegativeInfinity, "slope");
    // A NaN support point never reaches the block: the input gate refuses it.
    let nan = run(3.0, [f64::NAN, 0.0, 6.0, 10.0, 3.0]).unwrap_err();
    assert!(matches!(nan, OcError::InputNonFinite { .. }), "{nan:?}");
    let after = run(3.0, [2.0, 0.0, 6.0, 10.0, 3.0]).unwrap();
    assert!(
        after.is_empty(),
        "a refused frame publishes nothing later: {after:?}"
    );
    assert_eq!(
        sorted(run(4.0, [6.0, 0.0, 2.0, 10.0, 3.0]).unwrap()),
        both_checking_lines(4.0)
    );
}

#[test]
fn reference_frames_keep_the_warning_for_every_non_increasing_order() {
    let admit = NonFiniteInputPolicy::Admit;
    let (mut named, mut slotted) = (
        engine(ExecutionMode::Reference, admit),
        engine(ExecutionMode::Reference, admit),
    );
    let mut t = 0.0;
    for (x1, x2, warns) in [
        (2.0, 6.0, false),
        (6.0, 2.0, true),
        (4.0, 4.0, true),
        (0.0, -0.0, true),
        (-0.0, 0.0, true),
        (f64::NAN, 6.0, true),
        (2.0, f64::NAN, true),
        (f64::INFINITY, f64::INFINITY, true),
        (f64::NEG_INFINITY, f64::INFINITY, false),
        (-0.0, 5e-324, false),
        // Its slope overflows, which only a checked frame refuses.
        (5e-324, 0.0, true),
    ] {
        let seen = frame(&mut named, &mut slotted, t, [x1, 0.0, x2, 10.0, 3.0]).unwrap();
        let expected = if warns {
            both_checking_lines(t)
        } else {
            Vec::new()
        };
        assert_eq!(sorted(seen), expected, "x1 {x1:?}, x2 {x2:?}");
        t += 1.0;
    }
}

#[test]
fn checked_frames_refuse_a_falling_order_whose_run_or_slope_overflows() {
    let refuse = NonFiniteInputPolicy::Refuse;
    let (mut named, mut slotted) = (
        engine(ExecutionMode::Checked, refuse),
        engine(ExecutionMode::Checked, refuse),
    );
    let mut run = |t, x| frame(&mut named, &mut slotted, t, x);
    // A run of one subnormal: the rise of 10 over a run of -5e-324 overflows at the slope.
    let tiny = run(0.0, [5e-324, 0.0, 0.0, 10.0, 3.0]).unwrap_err();
    assert_line_refusal(&tiny, NumericKind::NegativeInfinity, "slope");
    // The run itself overflows: -MAX - MAX is -inf before any division.
    let wide = run(1.0, [f64::MAX, 0.0, -f64::MAX, 10.0, 3.0]).unwrap_err();
    assert_line_refusal(&wide, NumericKind::NegativeInfinity, "run");
    // Both Lines warned before each fault; the refusals published neither warning, then or now.
    assert_eq!(
        sorted(run(2.0, [6.0, 0.0, 2.0, 10.0, 3.0]).unwrap()),
        both_checking_lines(2.0)
    );
}

#[test]
fn checked_frames_refuse_infinite_support_points_at_the_boundary_before_any_line_runs() {
    for policy in [NonFiniteInputPolicy::Refuse, NonFiniteInputPolicy::Admit] {
        let (mut named, mut slotted) = (
            engine(ExecutionMode::Checked, policy),
            engine(ExecutionMode::Checked, policy),
        );
        let mut run = |t, x| frame(&mut named, &mut slotted, t, x);
        // Under `Admit` the first non-finite slot names the kind; `x1`'s slot precedes `x2`'s.
        for (t, x1, x2, kind) in [
            (0.0, f64::INFINITY, 6.0, NumericKind::PositiveInfinity),
            (1.0, 2.0, f64::NEG_INFINITY, NumericKind::NegativeInfinity),
            (
                2.0,
                f64::NEG_INFINITY,
                f64::INFINITY,
                NumericKind::NegativeInfinity,
            ),
            (
                3.0,
                f64::INFINITY,
                f64::INFINITY,
                NumericKind::PositiveInfinity,
            ),
        ] {
            let error = run(t, [x1, 0.0, x2, 10.0, 3.0]).unwrap_err();
            match policy {
                NonFiniteInputPolicy::Refuse => {
                    assert!(matches!(error, OcError::InputNonFinite { .. }), "{error:?}");
                }
                _ => {
                    let OcError::Numeric { fault, .. } = &error else {
                        panic!("{error:?}")
                    };
                    assert!(
                        matches!(fault.origin, NumericOrigin::BoundaryInput { .. }),
                        "{fault:?}"
                    );
                    assert_eq!(fault.kind, kind, "x1 {x1:?}, x2 {x2:?}");
                }
            }
        }
        // No Line ran on those frames, so nothing they raised reaches a later one.
        let quiet = run(4.0, [2.0, 0.0, 6.0, 10.0, 3.0]).unwrap();
        assert!(quiet.is_empty(), "{policy:?}: {quiet:?}");
        assert_eq!(
            sorted(run(5.0, [6.0, 0.0, 2.0, 10.0, 3.0]).unwrap()),
            both_checking_lines(5.0)
        );
    }
}

/// The three-Line document with an `Assert` beside the Lines, on a Boolean boundary input `ok`.
fn model_with_assert() -> Vec<u8> {
    let mut doc: Json = serde_json::from_slice(&model()).unwrap();
    let graph = doc["@graph"].as_array_mut().unwrap();
    let root = &mut graph[0];
    root["S231:containsBlock"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id": id("check")}));
    root["S231:hasInput"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id": id("ok")}));
    let boolean = json!({"@id": "S231:Boolean"});
    graph.extend([
        json!({"@id": id("check"),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Utilities.Assert",
            "S231:hasInput": {"@id": id("check.u")},
            "S231:hasParameter": {"@id": id("check.message")}}),
        json!({"@id": id("check.message"), "@type": "S231:Parameter",
            "S231:isOfDataType": {"@id": "S231:String"}, "S231:value": format!("\"{ALARM}\"")}),
        json!({"@id": id("check.u"), "@type": "S231:BooleanInput",
            "S231:isOfDataType": boolean.clone()}),
        json!({"@id": id("ok"), "@type": "S231:BooleanInput", "S231:isOfDataType": boolean,
            "S231:isConnectedTo": [{"@id": id("check.u")}]}),
    ]);
    serde_json::to_vec(&doc).unwrap()
}

#[test]
fn a_line_warning_and_an_assert_warning_fill_their_shared_reservation_exactly() {
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    let _ = engine
        .load_cxf(&model_with_assert())
        .expect("the reservation fits");
    let blob = engine.compile_blob().expect("the model compiles").bytes;
    // What the checked loader reserves, summed as `Candidate::build` sums it: one record per
    // emitting instance, with its class path and its message bytes.
    let decoded = oce_graph::blob::decode(&blob).unwrap();
    let (mut records, mut bytes) = (0, 0);
    for (instance, block) in decoded.model.blocks.iter().zip(&decoded.blocks) {
        let class = block.signature().class_path;
        if let Some(message) = oce_blocks::warning_message_bytes(class, &instance.params) {
            records += 1;
            bytes += class.len() + message;
        }
    }
    // By hand: `lin` and `above` at 14 + 25 bytes each, the Assert at 20 + 18; `free` is silent.
    let by_hand = 2 * (CLASS.len() + MESSAGE.len()) + ASSERT_CLASS.len() + ALARM.len();
    assert_eq!((records, bytes), (3, by_hand));
    assert_eq!(by_hand, 116);

    let mut named: Vec<(String, Value)> = INPUTS
        .iter()
        .zip([6.0, 0.0, 2.0, 10.0, 3.0])
        .map(|(i, v)| (id(i), Value::Real(v)))
        .collect();
    named.push((id("ok"), Value::Boolean(false)));
    let borrowed: Vec<_> = named.iter().map(|(p, v)| (p.as_str(), v.clone())).collect();
    let plan = engine.prepare_frame(1.0, &borrowed).unwrap();
    let done = engine
        .execute_frame(plan)
        .expect("every emitter fires within the reservation");
    let mut seen: Vec<_> = done
        .diagnostics()
        .iter()
        .map(|w| {
            let path = done.instance_path(w.block_index).unwrap().to_owned();
            (path, w.block.clone(), w.code, w.message.clone())
        })
        .collect();
    seen.sort_by(|a, b| a.0.cmp(&b.0));
    let line = |name: &str| {
        (
            id(name),
            CLASS.to_owned(),
            RuntimeWarningCode::LineSupportPointsNotIncreasing,
            MESSAGE.to_owned(),
        )
    };
    let assertion = (
        id("check"),
        ASSERT_CLASS.to_owned(),
        RuntimeWarningCode::AssertConditionFalse,
        ALARM.to_owned(),
    );
    assert_eq!(seen, [line("above"), assertion, line("lin")]);
    let used: usize = seen
        .iter()
        .map(|(_, class, _, message)| class.len() + message.len())
        .sum();
    assert_eq!((seen.len(), used), (records, bytes), "filled exactly");

    // The checked blob entry reserves from the same instances and accepts the same frame.
    #[derive(Default)]
    struct Tally(RefCell<(usize, usize)>);
    impl Diagnostics for Tally {
        fn warn(&self, source: &str, _: u32, _: RuntimeWarningCode, message: &str, _: f64) {
            let mut tally = self.0.borrow_mut();
            tally.0 += 1;
            tally.1 += source.len() + message.len();
        }
    }
    let mut executable = CheckedExecutable::from_blob(&blob).expect("the blob's reservation fits");
    let slot_values: Vec<_> = executable
        .inputs()
        .iter()
        .map(|input| {
            named
                .iter()
                .find(|(p, _)| p == input.path)
                .unwrap()
                .1
                .clone()
        })
        .collect();
    let tally = Tally::default();
    executable
        .execute_frame(1.0, &slot_values, &tally)
        .expect("every emitter fires within the blob's reservation");
    assert_eq!(tally.0.take(), (records, bytes));
}

#[test]
fn checked_reference_and_checked_blob_emit_the_same_warnings_in_the_same_order() {
    #[derive(Default)]
    struct Recorded(RefCell<Vec<(u32, RuntimeWarningCode, String, u64)>>);
    impl Diagnostics for Recorded {
        fn warn(&self, source: &str, index: u32, code: RuntimeWarningCode, message: &str, t: f64) {
            assert_eq!(source, CLASS);
            self.0
                .borrow_mut()
                .push((index, code, message.to_owned(), t.to_bits()));
        }
    }
    let mut checked = engine(ExecutionMode::Checked, NonFiniteInputPolicy::Refuse);
    let blob = checked.compile_blob().expect("the model compiles").bytes;
    let mut executable = CheckedExecutable::from_blob(&blob).expect("checked reservation fits");
    let falling = [6.0, 0.0, 2.0, 10.0, 3.0];
    let named = falling
        .iter()
        .zip(INPUTS)
        .map(|(v, i)| (id(i), Value::Real(*v)))
        .collect::<Vec<_>>();
    let borrowed: Vec<_> = named.iter().map(|(p, v)| (p.as_str(), v.clone())).collect();
    let plan = checked.prepare_frame(1.0, &borrowed).unwrap();
    let done = checked.execute_frame(plan).unwrap();
    let facade: Vec<_> = done
        .diagnostics()
        .iter()
        .map(|w| (w.block_index, w.code, w.message.clone(), w.t.to_bits()))
        .collect();
    assert_eq!(facade.len(), 2);
    let slot_values: Vec<_> = executable
        .inputs()
        .iter()
        .map(|input| {
            named
                .iter()
                .find(|(p, _)| p == input.path)
                .unwrap()
                .1
                .clone()
        })
        .collect();
    let recorded = Recorded::default();
    executable
        .execute_frame(1.0, &slot_values, &recorded)
        .expect("accepted");
    assert_eq!(recorded.0.take(), facade, "blob and facade warnings");
    let equal: Vec<_> = slot_values
        .iter()
        .enumerate()
        .map(|(slot, v)| {
            let path = executable.inputs()[slot].path;
            if path == id("x1") {
                Value::Real(2.0)
            } else {
                v.clone()
            }
        })
        .collect();
    let refused = executable
        .execute_frame(2.0, &equal, &recorded)
        .unwrap_err();
    let CheckedFrameError::Numeric { source: fault, .. } = refused else {
        panic!("{refused:?}")
    };
    assert_eq!(fault.kind, NumericKind::PositiveInfinity);
    assert!(
        recorded.0.take().is_empty(),
        "a refused frame delivers no warning"
    );
}
