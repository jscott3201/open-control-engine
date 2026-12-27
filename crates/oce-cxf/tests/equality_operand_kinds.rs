//! `==` and `<>` are refused with a Boolean, String or Real operand, alike in a parameter
//! binding and in a conditional guard (issue #1186).
//!
//! CDL §7.7.1 gives a Boolean parameter `and`, `or`, `not` and `fill(..)` only, and Modelica,
//! whose expressions CDL limits, forbids `==` and `<>` on Reals outside a function. The rule is
//! the parameter evaluator's, by the kind of each operand's value when it is evaluated, so every
//! path that evaluates an expression reads it: each form below is written as the guard of `cond`
//! and as the binding of a Boolean parameter `flag` on the composite of `guard_documents`, and
//! the two refusals name the same operator and operand kinds, under the code each path gives a
//! failed evaluation (`conditional-guard-unsupported`, `grounding-failed`). So are values of two
//! different enumeration types, which the evaluator answered `false` for before issue #1192
//! while only a guard refused them. A leaf member's
//! binding and an array parameter's are refused the same way. Two Integers, two values of one
//! enumeration type and every ordering stay decided, on both paths.

use oce_cxf::CxfError;
use oce_diag::DiagCode;
use serde_json::{Value as JsonValue, json};

use crate::guard_documents::*;

/// The root of `guard_documents` with one more Boolean parameter, `flag`, bound to `expression`,
/// and `cond` conditional on `guard`.
fn bound(expression: &str, guard: &str) -> JsonValue {
    let mut declared = declarations();
    declared.push(("flag", "S231:Boolean".to_owned(), json!(expression)));
    guarded_over(declared, guard)
}

/// Every diagnostic of a refused import, as code, subject and message.
fn refused_import(doc: &JsonValue) -> Vec<(DiagCode, Option<String>, String)> {
    match import(doc) {
        Err(CxfError::Validation { 0: diagnostics, .. }) => diagnostics
            .into_iter()
            .map(|d| (d.code, d.subject.as_deref().map(str::to_owned), d.message))
            .collect(),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The one finding a binding of `subject` comparing a `left` with a `right` by `op` is refused
/// with.
fn binding_refusal(
    subject: &str,
    op: &str,
    left: &str,
    right: &str,
) -> Vec<(DiagCode, Option<String>, String)> {
    vec![(
        DiagCode::GroundingFailed,
        Some(format!("{MODEL}.{subject}")),
        format!(
            "expression binding did not ground: {}",
            equality_reason(op, left, right)
        ),
    )]
}

/// Each refused form: the expression, its operator as the evaluator reads it, and the kinds of
/// its left and right operands' values.
const REFUSED: &[(&str, &str, &str, &str)] = &[
    // Booleans: parameters, literals, connectives and relations.
    ("a == b", "==", "Boolean", "Boolean"),
    ("a <> b", "<>", "Boolean", "Boolean"),
    ("a == true", "==", "Boolean", "Boolean"),
    ("(a or b) == true", "==", "Boolean", "Boolean"),
    ("(n > 1) == (x > 1)", "==", "Boolean", "Boolean"),
    ("true <> false", "<>", "Boolean", "Boolean"),
    // Strings.
    (r#"s == "ab!""#, "==", "String", "String"),
    (r#"s <> "ab""#, "<>", "String", "String"),
    (r#""K" == "K""#, "==", "String", "String"),
    // A Real literal, a Real parameter and the bare constants.
    ("1.5 == 1.5", "==", "Real", "Real"),
    ("x == 1.5", "==", "Real", "Real"),
    ("1.5 <> x", "<>", "Real", "Real"),
    ("x == x", "==", "Real", "Real"),
    ("pi <> pi", "<>", "Real", "Real"),
    // Signed zeros.
    ("-0.0 == 0.0", "==", "Real", "Real"),
    ("0.0 <> -0.0", "<>", "Real", "Real"),
    // A mixed Integer and Real pair is a Real comparison.
    ("n == 2.0", "==", "Integer", "Real"),
    ("2.0 == n", "==", "Real", "Integer"),
    ("n <> x", "<>", "Integer", "Real"),
    ("x == 2", "==", "Real", "Integer"),
    // A Real produced by `/`, by promotion or by a function, whatever the spelling.
    ("n / 2 == 1", "==", "Real", "Integer"),
    ("4 / 2 <> 2", "<>", "Real", "Integer"),
    ("n * x == 3", "==", "Real", "Integer"),
    ("sqrt(x * 6) == 3", "==", "Real", "Integer"),
    ("ceil(x) == 2", "==", "Real", "Integer"),
    ("floor(n) == n", "==", "Real", "Integer"),
    ("mod(x, 1) == 0.5", "==", "Real", "Real"),
    ("min(n, x) == x", "==", "Real", "Real"),
    ("max(n, x) == n", "==", "Real", "Integer"),
    ("sum({0.5, 1.0}) == x", "==", "Real", "Real"),
    ("{1.5, 2.5}[1] == x", "==", "Real", "Real"),
    // Unlike kinds name both.
    ("n == a", "==", "Integer", "Boolean"),
    ("s == 1", "==", "String", "Integer"),
    ("ctl == 1", "==", "Enumeration", "Integer"),
    ("a <> ctl", "<>", "Boolean", "Enumeration"),
    // Two enumeration types, each named by its canonical class path (issue #1192).
    (
        "heat == cool",
        "==",
        "Buildings.Controls.OBC.ASHRAE.G36.Types.HeatingCoil",
        "Buildings.Controls.OBC.ASHRAE.G36.Types.CoolingCoil",
    ),
    (
        "ctl <> heat",
        "<>",
        "Buildings.Controls.OBC.CDL.Types.SimpleController",
        "Buildings.Controls.OBC.ASHRAE.G36.Types.HeatingCoil",
    ),
    (
        "Buildings.Controls.OBC.ASHRAE.G36.Types.CoolingCoil.WaterBased == heat",
        "==",
        "Buildings.Controls.OBC.ASHRAE.G36.Types.CoolingCoil",
        "Buildings.Controls.OBC.ASHRAE.G36.Types.HeatingCoil",
    ),
    // Wherever it sits: neither connective skips an operand.
    ("a or x == 1.5", "==", "Real", "Real"),
    ("b and x == 1.5", "==", "Real", "Real"),
    ("not (x == 1.5)", "==", "Real", "Real"),
    ("n == 2 and x <> 1.5", "<>", "Real", "Real"),
];

#[test]
fn each_refused_form_is_refused_in_a_guard_naming_what_was_compared() {
    for (expression, op, left, right) in REFUSED {
        assert_eq!(
            refusal(expression),
            equality_refusal(op, left, right),
            "{expression}"
        );
    }
    // The C-style spelling is the same operator.
    assert_eq!(
        refusal("a != b"),
        equality_refusal("<>", "Boolean", "Boolean")
    );
    assert_eq!(refusal("x!=1.5"), equality_refusal("<>", "Real", "Real"));
}

#[test]
fn each_refused_form_is_refused_in_a_parameter_binding_naming_what_was_compared() {
    for (expression, op, left, right) in REFUSED {
        // `cond` is conditional on `a`, which holds: the binding alone is refused.
        assert_eq!(
            refused_import(&bound(expression, "a")),
            binding_refusal("flag", op, left, right),
            "{expression}"
        );
    }
}

#[test]
fn a_non_finite_operand_is_refused_as_non_finite_before_the_equality_on_both_paths() {
    // NaN and the infinities never reach the operator at load: the operand is refused where it
    // is produced.
    for (expression, value) in [
        ("x / 0 == x / 0", "inf"),
        ("-x / 0 <> x / 0", "-inf"),
        ("0.0 / 0 == 0.0 / 0", "NaN"),
        ("0.0 / 0 <> 1.0", "NaN"),
        ("1.0 == 0.0 / 0", "NaN"),
        ("1e400 == 1e400", "inf"),
    ] {
        assert_eq!(
            refusal(expression),
            [(
                DiagCode::ConditionalGuardUnsupported,
                format!(
                    "conditional guard failed to evaluate: expression produced a non-finite \
                     Real ({value}); load-time values must be finite"
                )
            )],
            "{expression}"
        );
        assert_eq!(
            refused_import(&bound(expression, "a")),
            [(
                DiagCode::NonFiniteParameter,
                Some(MODEL.to_owned()),
                format!(
                    "parameter `flag` on `{MODEL}` must be finite; its expression produced a \
                     non-finite intermediate ({value})"
                )
            )],
            "{expression}"
        );
    }
}

#[test]
fn each_accepted_form_is_decided_in_a_guard_and_through_a_binding() {
    let pi = format!("{CDL_TYPES}.SimpleController.PI");
    let p = format!("{CDL_TYPES}.SimpleController.P");
    for (expression, holds) in [
        // Two Integers.
        ("n == 2", true),
        ("n <> 2", false),
        ("n + 1 == 3", true),
        ("div(n, 2) == 1", true),
        ("integer(x) == 1", true),
        ("size({1.5, 2.5}, 1) == n", true),
        ("9007199254740993 == 9007199254740992", false),
        // Two values of one enumeration type, beyond the §7.7.1 text.
        (format!("ctl == {pi}").as_str(), true),
        (format!("{p} == ctl").as_str(), false),
        ("ctl <> ctl2", false),
        // Every ordering on Reals and Integers, and the rewrites of a refused equality.
        ("x > 1.5", false),
        ("x >= 1.5", true),
        ("x < 1.5", false),
        ("x <= 1.5", true),
        ("n >= 2.0", true),
        ("n / 2 >= 1 and n / 2 <= 1", true),
        ("x >= 1.5 and x <= 1.5", true),
        ("abs(x - 1.5) <= 1e-9", true),
        ("-0.0 >= 0.0 and -0.0 <= 0.0", true),
        ("(a and b) or (not a and not b)", false),
    ] {
        let expected = if holds {
            Decision::Kept
        } else {
            Decision::Pruned
        };
        assert_eq!(decided(expression), expected, "guard {expression}");
        let graph = import(&bound(expression, "flag"))
            .unwrap_or_else(|error| panic!("binding {expression}: {error:?}"));
        assert_eq!(
            graph.blocks.len(),
            if holds { 2 } else { 1 },
            "binding {expression}"
        );
    }
}

#[test]
fn a_leaf_member_binding_and_an_array_binding_are_refused_the_same_way() {
    // The Real member `k` of the constant `blk`, bound to an expression over the root's `x`.
    let mut doc = guarded("a");
    let member = format!("{MODEL}.blk.k");
    let node = doc["@graph"]
        .as_array_mut()
        .expect("a graph")
        .iter_mut()
        .find(|node| node["@id"] == member.as_str())
        .expect("the member node");
    node["S231:value"] = json!("x == 1.5");
    assert_eq!(
        refused_import(&doc),
        binding_refusal("blk.k", "==", "Real", "Real")
    );
    // The same member as an array of two, whose expression holds a refused element.
    let array = |value: &str| {
        let mut doc = guarded("a");
        let node = doc["@graph"]
            .as_array_mut()
            .expect("a graph")
            .iter_mut()
            .find(|node| node["@id"] == member.as_str())
            .expect("the member node");
        node["S231:label"] = json!("k[2]");
        node["S231:isArray"] = json!(true);
        node["S231:numberDimensions"] = json!(1);
        node["S231:sizeOfDimensions"] = json!("(2)");
        node["S231:value"] = json!(value);
        doc
    };
    assert_eq!(
        import(&array("{n + 0.5, x}"))
            .expect("grounded")
            .blocks
            .len(),
        2
    );
    assert_eq!(
        refused_import(&array("{x == 1.5, a}")),
        binding_refusal("blk.k", "==", "Real", "Real")
    );
    assert_eq!(
        refused_import(&array("fill(n <> 2.0, 2)")),
        binding_refusal("blk.k", "<>", "Integer", "Real")
    );
}

#[test]
fn a_connector_bound_written_as_a_refused_equality_does_not_ground() {
    // Before issue #1186 the bound evaluated to a Boolean, which the bound's own check refuses
    // as no number (`malformed-document` in `resolve/attrs.rs`); it is now refused where it is
    // evaluated, so the code is `grounding-failed`.
    let mut doc = guarded("a");
    let output = format!("{MODEL}.out");
    let node = doc["@graph"]
        .as_array_mut()
        .expect("a graph")
        .iter_mut()
        .find(|node| node["@id"] == output.as_str())
        .expect("the root output");
    node["S231:min"] = json!("1.5 == 1.5");
    let refused = refused_import(&doc);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0].0, DiagCode::GroundingFailed, "{refused:?}");
    assert!(
        refused[0]
            .2
            .ends_with(&equality_reason("==", "Real", "Real")),
        "{}",
        refused[0].2
    );
}

#[test]
fn the_refusal_is_the_same_on_every_load() {
    for expression in ["a == b", "n / 2 == 1", r#"s <> "ab""#] {
        let guard = refusal(expression);
        let binding = refused_import(&bound(expression, "a"));
        for _ in 0..3 {
            assert_eq!(refusal(expression), guard, "{expression}");
            assert_eq!(
                refused_import(&bound(expression, "a")),
                binding,
                "{expression}"
            );
        }
    }
}
