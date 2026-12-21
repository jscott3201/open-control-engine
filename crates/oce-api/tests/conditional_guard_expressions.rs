//! A conditional guard written as any CDL Boolean parameter expression decides the model the
//! facade loads and runs (issue #1156).
//!
//! The root `S` declares an Integer, a Real, a Boolean and an enumeration. Its constant `on`
//! drives the root output `on_out` and is conditional on a guard that holds; its constant `off` is
//! conditional on one that fails. Before issue #1156 both guards were refused: relations,
//! arithmetic, Table 7.2 functions and an enumeration literal on the left were outside the
//! accepted subset.

use oce_api::{Engine, OcError, Value};

const NS: &str = "http://example.org#";
const PI: &str = "Buildings.Controls.OBC.CDL.Types.SimpleController.PI";

/// The guard of `on`: a relation, arithmetic, an absolute value, a sum over a comprehension and
/// an enumeration literal on the left of `==`. It holds for `n = 3`, `x = 0.25`, `ctl = PI`.
fn holding_guard() -> String {
    format!("n > 2 and abs(x - 0.5) < 0.5 and sum(i for i in 1:n) == 6 and {PI} == ctl")
}

/// The guard of `off`: it fails for `n = 3` and `flag = false`.
const FAILING_GUARD: &str = "mod(n, 2) == 0 or flag";

fn document(on_guard: &str, off_guard: &str) -> String {
    let parameter = |name: &str, datatype: &str, value: &str| {
        format!(
            r#"{{"@id":"{NS}S.{name}","@type":"S231:Parameter","S231:isOfDataType":{{"@id":"{datatype}"}},"S231:value":{value}}}"#
        )
    };
    let constant = |name: &str, k: &str, guard: Option<&str>, drives: Option<&str>| {
        let guard = guard.map_or(String::new(), |guard| {
            format!(r#""S231:isConditionalComponent":true,"S231:conditionalExpression":"{guard}","#)
        });
        let drives = drives.map_or(String::new(), |output| {
            format!(r#","S231:isConnectedTo":{{"@id":"{NS}S.{output}"}}"#)
        });
        [
            format!(
                r#"{{"@id":"{NS}S.{name}",{guard}"@type":"{NS}Buildings.Controls.OBC.CDL.Reals.Sources.Constant","S231:hasParameter":{{"@id":"{NS}S.{name}.k"}},"S231:hasOutput":{{"@id":"{NS}S.{name}.y"}}}}"#
            ),
            format!(r#"{{"@id":"{NS}S.{name}.k","S231:value":{k}}}"#),
            format!(
                r#"{{"@id":"{NS}S.{name}.y","@type":"S231:RealOutput","S231:isOfDataType":{{"@id":"S231:Real"}}{drives}}}"#
            ),
        ]
        .join(",\n")
    };
    let output = |name: &str| {
        format!(
            r#"{{"@id":"{NS}S.{name}","@type":"S231:RealOutput","S231:isOfDataType":{{"@id":"S231:Real"}}}}"#
        )
    };
    let graph = [
        format!(
            r#"{{"@id":"{NS}S","@type":"S231:Block","S231:hasParameter":[{{"@id":"{NS}S.n"}},{{"@id":"{NS}S.x"}},{{"@id":"{NS}S.flag"}},{{"@id":"{NS}S.ctl"}}],"S231:containsBlock":[{{"@id":"{NS}S.on"}},{{"@id":"{NS}S.off"}}],"S231:hasOutput":{{"@id":"{NS}S.on_out"}}}}"#
        ),
        parameter("n", "S231:Integer", "3"),
        parameter("x", "S231:Real", "0.25"),
        parameter("flag", "S231:Boolean", "false"),
        parameter(
            "ctl",
            &format!("{NS}Buildings.Controls.OBC.CDL.Types.SimpleController"),
            &format!(r#""{PI}""#),
        ),
        constant("on", "2.0", Some(on_guard), Some("on_out")),
        constant("off", "5.0", Some(off_guard), None),
        output("on_out"),
    ];
    format!(
        r#"{{"@context":{{"S231":"http://data.ashrae.org/S231#"}},"@graph":[{}]}}"#,
        graph.join(",\n")
    )
}

fn load(doc: &str) -> Result<Engine, OcError> {
    let mut engine = Engine::new();
    engine.load_cxf(doc.as_bytes()).map(|_| engine)
}

fn error_codes(error: &OcError) -> Vec<String> {
    let mut codes: Vec<String> = error
        .all_diagnostics()
        .filter(|d| d.is_error())
        .map(|d| d.code.as_str().to_owned())
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

#[test]
fn a_cdl_guard_expression_decides_the_model_the_facade_loads_and_runs() {
    let doc = document(&holding_guard(), FAILING_GUARD);
    let mut engine = Engine::new();
    let (report, _) = engine
        .load_cxf(doc.as_bytes())
        .unwrap_or_else(|e| panic!("both guards decide: {e:?}"));
    assert_eq!(report.block_count, 1, "`on` is kept and `off` pruned");
    let prepared = engine.prepare_frame(0.0, &[]).expect("a frame");
    let completed = engine.execute_frame(prepared).expect("a run");
    assert_eq!(completed.outputs().len(), 1);
    let (path, value) = &completed.outputs()[0];
    assert_eq!(path, &format!("{NS}S.on_out"));
    assert!(value.bit_eq(&Value::Real(2.0)), "{value:?}");
}

#[test]
fn the_decision_is_the_model_whatever_expression_writes_it() {
    // The guard is read at load and leaves no trace in the model: an expression that holds and
    // the literal `true` load one model, with one content id and one compiled blob.
    let identity = |on_guard: &str, off_guard: &str| {
        let engine = load(&document(on_guard, off_guard))
            .unwrap_or_else(|e| panic!("{on_guard} / {off_guard}: {e:?}"));
        (
            engine.content_id().expect("an id").as_str().to_owned(),
            engine.compile_blob().expect("a blob").bytes,
        )
    };
    let expressions = identity(&holding_guard(), FAILING_GUARD);
    assert_eq!(identity("true", "false"), expressions);
    assert_eq!(identity("not flag", "flag"), expressions);
    for _ in 0..3 {
        assert_eq!(identity(&holding_guard(), FAILING_GUARD), expressions);
    }
}

#[test]
fn an_equality_on_a_boolean_or_real_operand_is_refused_through_the_facade() {
    // Issue #1186: `==` and `<>` compare two Integers or two values of one enumeration type.
    // The refusal is by the kind of each operand's value: `n / 3` is a Real though `n` is not.
    for (guard, op, left, right) in [
        ("flag == false", "==", "Boolean", "Boolean"),
        ("flag <> (n > 2)", "<>", "Boolean", "Boolean"),
        ("x == 0.25", "==", "Real", "Real"),
        ("x != 0.25", "<>", "Real", "Real"),
        ("n == 3.0", "==", "Integer", "Real"),
        ("n / 3 == 1", "==", "Real", "Integer"),
        ("abs(x) == x", "==", "Real", "Real"),
        ("n > 2 and x <> 1", "<>", "Real", "Integer"),
    ] {
        let error = load(&document(guard, FAILING_GUARD))
            .err()
            .unwrap_or_else(|| panic!("{guard}: loaded"));
        let refused: Vec<_> = error
            .all_diagnostics()
            .filter(|d| d.is_error())
            .map(|d| {
                (
                    d.code.as_str().to_owned(),
                    d.subject.as_deref().map(str::to_owned),
                    d.message.to_string(),
                )
            })
            .collect();
        assert_eq!(
            refused,
            [(
                "conditional-guard-unsupported".to_owned(),
                Some(format!("{NS}S.on")),
                format!(
                    "conditional guard failed to evaluate: `{op}` between {left} and {right} is \
                     not a CDL parameter expression: `==` and `<>` compare two Integers, or two \
                     values of one enumeration type"
                )
            )],
            "{guard}"
        );
    }
    // Each refused equality rewritten as CDL writes it decides what the equality decided, for
    // `n = 3`, `x = 0.25` and `flag = false`: a rewrite that holds keeps `on` and one that fails
    // prunes `off`, so either way the model is the one the literal guards load. `n / 2 == 1` was
    // false for `n = 3` (1.5 is not 1), and so are its rewrites.
    let model = |on_guard: &str, off_guard: &str| {
        load(&document(on_guard, off_guard))
            .unwrap_or_else(|e| panic!("{on_guard} / {off_guard}: {e:?}"))
            .content_id()
            .expect("an id")
            .as_str()
            .to_owned()
    };
    let reference = model("true", "false");
    for (rewritten, held) in [
        // `flag == false` and `flag == true`.
        ("(flag and false) or (not flag and not false)", true),
        ("(flag and true) or (not flag and not true)", false),
        // `x == 0.25` and `x == 0.5`.
        ("x >= 0.25 and x <= 0.25", true),
        ("x >= 0.5 and x <= 0.5", false),
        // `n / 3 == 1` and `n / 2 == 1`.
        ("n == 3", true),
        ("n / 3 >= 1 and n / 3 <= 1", true),
        ("n == 2", false),
        ("n / 2 >= 1 and n / 2 <= 1", false),
    ] {
        let loaded = if held {
            model(rewritten, "false")
        } else {
            model("true", rewritten)
        };
        assert_eq!(loaded, reference, "{rewritten}");
    }
    // An Integer division is no rewrite of `/`: `div(n, 2) == 1` holds for `n = 3`, where
    // `n / 2 == 1` did not, so as the guard of `off` it keeps a block the equality pruned.
    assert_eq!(model("div(n, 2) == 1", "false"), reference);
    let mut engine = Engine::new();
    let (report, _) = engine
        .load_cxf(document("true", "div(n, 2) == 1").as_bytes())
        .expect("both guards hold");
    assert_eq!(report.block_count, 2, "`off` is kept");
}

#[test]
fn a_guard_outside_cdl_or_that_cannot_be_decided_is_refused_through_the_facade() {
    for (guard, code) in [
        (
            "if flag then false else true",
            "conditional-guard-unsupported",
        ),
        ("exp(x) > 1", "conditional-guard-unsupported"),
        ("n + 1", "conditional-guard-unsupported"),
        ("sqrt(-x) > 0", "conditional-guard-unsupported"),
        ("missing > 1", "conditional-guard-unknown-parameter"),
        ("on.y > 1", "conditional-guard-unsupported"),
    ] {
        let error = load(&document(guard, FAILING_GUARD))
            .err()
            .unwrap_or_else(|| panic!("{guard}: loaded"));
        let refused: Vec<_> = error
            .all_diagnostics()
            .filter(|d| d.is_error() && d.code.as_str() == code)
            .collect();
        assert_eq!(refused.len(), 1, "{guard}: {:?}", error_codes(&error));
        assert_eq!(
            refused[0].subject.as_deref(),
            Some(format!("{NS}S.on").as_str()),
            "{guard}"
        );
    }
}
