//! `CDL.Reals.Line`'s support-point warning through the facade and the checked blob entry
//! (issue #767).
//!
//! Analytical oracle: the pinned Buildings `Reals/Line.mo`, lines 35-39, asserts `x2 > x1` at
//! warning level when `limitBelow or limitAbove`. Every expected warning below is derived from
//! that condition by hand; none is engine output read back. Three Lines share five boundary
//! inputs: `lin` with both limits at their default (on), `above` with only `limitAbove` on, and
//! `free` with both off. A frame whose support points do not increase warns once for each of the
//! first two and never for `free`. Checked execution refuses equal support points at the slope
//! and a NaN at the boundary, discarding the frame's warnings; reference execution keeps them.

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

fn assert_slope_refusal(error: &OcError, kind: NumericKind) {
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
    assert_eq!(site, NumericSite::Expression(slope()));
}

fn slope() -> NumericExpression {
    *NumericExpression::ALL
        .iter()
        .find(|e| e.as_str() == "slope")
        .unwrap()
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
    assert_slope_refusal(&equal, NumericKind::PositiveInfinity);
    let signed = run(3.0, [0.0, 0.0, -0.0, 10.0, 3.0]).unwrap_err();
    assert_slope_refusal(&signed, NumericKind::NegativeInfinity);
    // A NaN support point never reaches the block: the input gate refuses it.
    let nan = run(3.0, [f64::NAN, 0.0, 6.0, 10.0, 3.0]).unwrap_err();
    assert!(matches!(nan, OcError::InputNonFinite(_)), "{nan:?}");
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
    let CheckedFrameError::Numeric(fault) = refused else {
        panic!("{refused:?}")
    };
    assert_eq!(fault.kind, NumericKind::PositiveInfinity);
    assert!(
        recorded.0.take().is_empty(),
        "a refused frame delivers no warning"
    );
}
