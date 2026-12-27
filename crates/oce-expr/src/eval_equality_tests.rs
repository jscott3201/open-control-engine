//! Unit tests for `==` and `<>` in `eval.rs` (issue #1186): two Integers and two values of one
//! enumeration type compare; every other pair of operand kinds is refused with
//! [`ExprError::UnsupportedEquality`], naming the operator and both kinds. The rule reads the
//! kind of each operand's value at evaluation, never its spelling, and is the same under
//! [`eval_str`] and the strict-finite [`eval_str_finite`] every load path uses. The orderings
//! are untouched.

use std::sync::Arc;

use oce_model::{EnumClassId, Value, enum_class_id, enum_member_ordinal};

use super::{BinOp, EvalResult, ExprAst, ExprError, Scope, eval, eval_str, eval_str_finite};

const SIMPLE_CONTROLLER: &str = "Buildings.Controls.OBC.CDL.Types.SimpleController";
const SMOOTHNESS: &str = "Buildings.Controls.OBC.CDL.Types.Smoothness";

/// A scope of named scalars and one array, with the production enumeration lookups.
struct Named(Vec<(&'static str, EvalResult)>);

impl Scope for Named {
    fn lookup(&self, name: &str) -> Option<&EvalResult> {
        self.0
            .iter()
            .find(|(entry, _)| *entry == name)
            .map(|(_, value)| value)
    }

    fn enum_class(&self, qualified: &str) -> Option<EnumClassId> {
        enum_class_id(qualified)
    }

    fn enum_ordinal(&self, class: EnumClassId, literal: &str) -> Option<u32> {
        enum_member_ordinal(class, literal)
    }
}

fn controller(ordinal: u32) -> Value {
    Value::Enum {
        class: EnumClassId::SIMPLE_CONTROLLER,
        ordinal,
    }
}

/// Booleans `a` (true) and `b` (false), Integer `n` (2), Reals `x` (1.5), `zero` (0.0),
/// `negZero` (-0.0), `nanK` and `infK`, String `s` (`K`), enumerations `ctl` and `ctl2`
/// (both `SimpleController` member 2) and `smooth` (`Smoothness` member 1).
fn scope() -> Named {
    Named(
        [
            ("a", Value::Boolean(true)),
            ("b", Value::Boolean(false)),
            ("n", Value::Integer(2)),
            ("x", Value::Real(1.5)),
            ("zero", Value::Real(0.0)),
            ("negZero", Value::Real(-0.0)),
            ("nanK", Value::Real(f64::NAN)),
            ("infK", Value::Real(f64::INFINITY)),
            ("s", Value::String(Arc::from("K"))),
            ("ctl", controller(2)),
            ("ctl2", controller(2)),
            (
                "smooth",
                Value::Enum {
                    class: EnumClassId::SMOOTHNESS,
                    ordinal: 1,
                },
            ),
        ]
        .into_iter()
        .map(|(name, value)| (name, EvalResult::Scalar(value)))
        .collect(),
    )
}

/// A result with its value rendered, so that a refusal can be compared whole ([`EvalResult`]
/// has no equality: a Real is compared by bits).
fn shown(result: Result<EvalResult, ExprError>) -> Result<String, ExprError> {
    result.map(|value| format!("{value:?}"))
}

fn unsupported(op: BinOp, left: &'static str, right: &'static str) -> ExprError {
    ExprError::UnsupportedEquality { op, left, right }
}

/// Assert `left == right` and `left <> right` are each refused naming the operator and the two
/// kinds, under the default and the strict-finite evaluation alike.
#[track_caller]
fn assert_refused(left: &str, right: &str, left_kind: &'static str, right_kind: &'static str) {
    for (symbol, op) in [("==", BinOp::Eq), ("<>", BinOp::Ne)] {
        let text = format!("{left} {symbol} {right}");
        let expected = unsupported(op, left_kind, right_kind);
        assert_eq!(
            shown(eval_str(&text, &scope())),
            Err(expected.clone()),
            "`{text}` (default)"
        );
        assert_eq!(
            shown(eval_str_finite(&text, &scope())),
            Err(expected),
            "`{text}` (strict)"
        );
    }
}

/// Assert `text` evaluates to the Boolean `expected` under both evaluations.
#[track_caller]
fn assert_decided(text: &str, expected: bool) {
    for (mode, result) in [
        ("default", eval_str(text, &scope())),
        ("strict", eval_str_finite(text, &scope())),
    ] {
        let Ok(EvalResult::Scalar(value)) = result else {
            panic!("`{text}` ({mode}) must evaluate: {result:?}")
        };
        assert!(
            value.bit_eq(&Value::Boolean(expected)),
            "`{text}` ({mode}): {value:?}, expected {expected}"
        );
    }
}

#[test]
fn boolean_equality_is_refused_for_literals_parameters_and_relations() {
    assert_refused("true", "true", "Boolean", "Boolean");
    assert_refused("true", "false", "Boolean", "Boolean");
    assert_refused("a", "b", "Boolean", "Boolean");
    assert_refused("a", "true", "Boolean", "Boolean");
    assert_refused("(a or b)", "true", "Boolean", "Boolean");
    assert_refused("(n > 1)", "(x > 1)", "Boolean", "Boolean");
    assert_refused("(not a)", "b", "Boolean", "Boolean");
}

#[test]
fn string_equality_is_refused_for_literals_and_parameters() {
    assert_refused("\"K\"", "\"K\"", "String", "String");
    assert_refused("\"K\"", "\"degC\"", "String", "String");
    assert_refused("s", "\"K\"", "String", "String");
    assert_refused("\"\"", "s", "String", "String");
}

#[test]
fn real_equality_is_refused_for_literals_parameters_and_constants() {
    assert_refused("1.5", "1.5", "Real", "Real");
    assert_refused("x", "1.5", "Real", "Real");
    assert_refused("1.5", "x", "Real", "Real");
    assert_refused("x", "x", "Real", "Real");
    assert_refused("1e0", "1.0", "Real", "Real");
    // The bare constants and their qualified alias are Reals.
    assert_refused("pi", "pi", "Real", "Real");
    assert_refused("inf", "Modelica.Constants.inf", "Real", "Real");
    assert_refused("eps", "small", "Real", "Real");
}

#[test]
fn a_mixed_integer_and_real_pair_is_a_real_comparison_and_is_refused() {
    assert_refused("2", "2.0", "Integer", "Real");
    assert_refused("2.0", "2", "Real", "Integer");
    assert_refused("n", "x", "Integer", "Real");
    assert_refused("x", "n", "Real", "Integer");
    assert_refused("n", "2.0", "Integer", "Real");
    // 2^53 + 1 has no Real; the pair is refused, not rounded and compared.
    assert_refused("9007199254740993", "9007199254740992.0", "Integer", "Real");
}

#[test]
fn the_refusal_goes_by_the_kind_of_the_value_not_by_the_spelling() {
    // `/` always yields a Real, whatever its operands.
    assert_refused("n / 2", "1", "Real", "Integer");
    assert_refused("4 / 2", "2", "Real", "Integer");
    assert_refused(
        "9007199254740993 / 1",
        "9007199254740992",
        "Real",
        "Integer",
    );
    // Arithmetic promoted by one Real operand.
    assert_refused("n * x", "3", "Real", "Integer");
    assert_refused("n + 0.0", "n", "Real", "Integer");
    assert_refused("-x", "-x", "Real", "Real");
    // Functions that yield a Real, or a Real for a Real argument.
    assert_refused("sqrt(4)", "2", "Real", "Integer");
    assert_refused("floor(x)", "1", "Real", "Integer");
    assert_refused("ceil(n)", "2", "Real", "Integer");
    assert_refused("abs(x)", "1.5", "Real", "Real");
    assert_refused("min(n, x)", "x", "Real", "Real");
    assert_refused("max(n, x)", "n", "Real", "Integer");
    assert_refused("mod(x, 1)", "0.5", "Real", "Real");
    assert_refused("rem(x, 1)", "0.5", "Real", "Real");
    assert_refused("div(x, 1)", "1", "Real", "Integer");
    assert_refused("sum({0.5, 1.0})", "x", "Real", "Real");
    assert_refused("max({1.0, 1.5})", "x", "Real", "Real");
    assert_refused("sum(i * x for i in 1:2)", "4.5", "Real", "Real");
}

#[test]
fn signed_zeros_are_refused_like_any_other_reals() {
    assert_refused("-0.0", "0.0", "Real", "Real");
    assert_refused("0.0", "-0.0", "Real", "Real");
    assert_refused("negZero", "zero", "Real", "Real");
    assert_refused("-(x * 0)", "x * 0", "Real", "Real");
    assert_refused("negZero", "0", "Real", "Integer");
}

#[test]
fn a_non_finite_operand_is_refused_as_a_real_by_default_and_as_non_finite_at_load() {
    for (left, right, value) in [
        ("nanK", "nanK", "NaN"),
        ("infK", "infK", "inf"),
        ("0/0", "0/0", "NaN"),
        ("1/0", "1/0", "inf"),
        ("-1/0", "1/0", "-inf"),
        ("nanK", "1.0", "NaN"),
        ("1e400", "1e400", "inf"),
    ] {
        for (symbol, op) in [("==", BinOp::Eq), ("<>", BinOp::Ne)] {
            let text = format!("{left} {symbol} {right}");
            // The default evaluation carries the IEEE value to the operator, which refuses it.
            assert_eq!(
                shown(eval_str(&text, &scope())),
                Err(unsupported(op, "Real", "Real")),
                "`{text}` (default)"
            );
            // The strict evaluation refuses the operand where it is produced, before the
            // operator sees it.
            assert_eq!(
                shown(eval_str_finite(&text, &scope())),
                Err(ExprError::NonFinite { value }),
                "`{text}` (strict)"
            );
        }
    }
    // A finite Real beside a non-finite one: the left operand is evaluated first.
    assert_eq!(
        shown(eval_str_finite("x == nanK", &scope())),
        Err(ExprError::NonFinite { value: "NaN" })
    );
}

#[test]
fn every_pair_of_unlike_kinds_is_refused_naming_both() {
    let enumeration = format!("{SIMPLE_CONTROLLER}.PI");
    assert_refused("true", "1", "Boolean", "Integer");
    assert_refused("1", "true", "Integer", "Boolean");
    assert_refused("a", "x", "Boolean", "Real");
    assert_refused("\"a\"", "1", "String", "Integer");
    assert_refused("1", "\"a\"", "Integer", "String");
    assert_refused("s", "a", "String", "Boolean");
    assert_refused("x", "s", "Real", "String");
    assert_refused("ctl", "1", "Enumeration", "Integer");
    assert_refused("1", "ctl", "Integer", "Enumeration");
    assert_refused(&enumeration, "2", "Enumeration", "Integer");
    assert_refused("ctl", "2.0", "Enumeration", "Real");
    assert_refused("a", "ctl", "Boolean", "Enumeration");
    assert_refused("ctl", "\"PI\"", "Enumeration", "String");
}

/// Every ordered pair of the five value kinds, over several values of each, with both
/// operators: accepted exactly for two Integers and for two enumeration values, and otherwise
/// refused naming the operator and the two kinds in the order written.
#[test]
fn the_accepted_pairs_are_exactly_two_integers_and_two_enumeration_values() {
    let samples: Vec<(&'static str, Vec<Value>)> = vec![
        (
            "Real",
            [0.0, -0.0, 1.5, f64::MAX, f64::MIN_POSITIVE, 1e300]
                .into_iter()
                .map(Value::Real)
                .collect(),
        ),
        (
            "Integer",
            [0, 2, -7, i64::MAX, i64::MIN]
                .into_iter()
                .map(Value::Integer)
                .collect(),
        ),
        ("Boolean", vec![Value::Boolean(true), Value::Boolean(false)]),
        (
            "String",
            ["", "K", "true", "1"]
                .into_iter()
                .map(|text| Value::String(Arc::from(text)))
                .collect(),
        ),
        ("Enumeration", vec![controller(1), controller(2)]),
    ];
    let mut accepted = 0;
    let mut refused = 0;
    for (left_kind, lefts) in &samples {
        for (right_kind, rights) in &samples {
            for left in lefts {
                for right in rights {
                    let names = Named(vec![
                        ("l", EvalResult::Scalar(left.clone())),
                        ("r", EvalResult::Scalar(right.clone())),
                    ]);
                    for (text, op) in [("l == r", BinOp::Eq), ("l <> r", BinOp::Ne)] {
                        let comparable = left_kind == right_kind
                            && matches!(*left_kind, "Integer" | "Enumeration");
                        for result in [eval_str(text, &names), eval_str_finite(text, &names)] {
                            if comparable {
                                let equal = left.bit_eq(right);
                                let expected = Value::Boolean(equal == (op == BinOp::Eq));
                                let Ok(EvalResult::Scalar(value)) = result else {
                                    panic!("{left:?} {op:?} {right:?}: {result:?}")
                                };
                                assert!(
                                    value.bit_eq(&expected),
                                    "{left:?} {op:?} {right:?}: {value:?}"
                                );
                                accepted += 1;
                            } else {
                                assert_eq!(
                                    shown(result),
                                    Err(unsupported(op, left_kind, right_kind)),
                                    "{left:?} {op:?} {right:?}"
                                );
                                refused += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    // 25 Integer pairs and 4 enumeration pairs, of 19 * 19 = 361, each under two operators and
    // two evaluations.
    assert_eq!(accepted, (25 + 4) * 4);
    assert_eq!(refused, (361 - 29) * 4);
}

#[test]
fn integer_equality_is_exact_across_the_whole_range() {
    assert_decided("2 == 2", true);
    assert_decided("2 <> 3", true);
    assert_decided("n == 2", true);
    assert_decided("n <> 2", false);
    assert_decided("n + 1 == 3", true);
    assert_decided("-n == -2", true);
    // Functions that yield an Integer for Integer arguments, or always.
    assert_decided("div(7, 2) == 3", true);
    assert_decided("mod(-3, 2) == 1", true);
    assert_decided("rem(-3, 2) == -1", true);
    assert_decided("abs(-n) == 2", true);
    assert_decided("min(n, 3) == n", true);
    assert_decided("integer(x) == 1", true);
    assert_decided("sign(x - 2) == -1", true);
    assert_decided("size({1.5, 2.5}, 1) == 2", true);
    assert_decided("sum(i for i in 1:n) == 3", true);
    // Past 2^53, where a comparison through `f64` would call these equal.
    assert_decided("9007199254740993 == 9007199254740992", false);
    assert_decided("9007199254740993 <> 9007199254740992", true);
    assert_decided("9007199254740993 - 1 == 9007199254740992", true);
    assert_decided("9223372036854775807 == 9223372036854775806", false);
    assert_decided("-9223372036854775808 == -9223372036854775807 - 1", true);
}

#[test]
fn enumeration_equality_of_one_type_is_decided_both_ways() {
    let pi = format!("{SIMPLE_CONTROLLER}.PI");
    let p = format!("{SIMPLE_CONTROLLER}.P");
    assert_decided(&format!("ctl == {pi}"), true);
    assert_decided(&format!("{pi} == ctl"), true);
    assert_decided(&format!("ctl <> {pi}"), false);
    assert_decided(&format!("ctl == {p}"), false);
    assert_decided(&format!("ctl <> {p}"), true);
    assert_decided("ctl == ctl2", true);
    assert_decided("ctl <> ctl2", false);
    assert_decided(&format!("{p} == {pi}"), false);
}

#[test]
fn enumeration_values_of_two_types_are_refused_naming_both_types() {
    // Answered `false` (and `<>` answered `true`) before issue #1192, so a binding comparing
    // two types grounded silently. `smooth` holds ordinal 1, as `SimpleController.P` does: the
    // ordinals agreeing decides nothing.
    let p = format!("{SIMPLE_CONTROLLER}.P");
    assert_refused("smooth", &p, SMOOTHNESS, SIMPLE_CONTROLLER);
    assert_refused(&p, "smooth", SIMPLE_CONTROLLER, SMOOTHNESS);
    assert_refused("ctl", "smooth", SIMPLE_CONTROLLER, SMOOTHNESS);
    assert_refused(
        &format!("{SMOOTHNESS}.LinearSegments"),
        &p,
        SMOOTHNESS,
        SIMPLE_CONTROLLER,
    );
    assert_eq!(
        eval_str("ctl <> smooth", &scope()).unwrap_err().to_string(),
        format!(
            "`<>` between {SIMPLE_CONTROLLER} and {SMOOTHNESS} is not a CDL parameter \
             expression: `==` and `<>` compare two Integers, or two values of one enumeration type"
        )
    );
    // A class the model's table does not hold is named generically, never by document text;
    // two values of one such class still compare.
    let unlisted = |class: u32, ordinal: u32| {
        EvalResult::Scalar(Value::Enum {
            class: EnumClassId(class),
            ordinal,
        })
    };
    let names = Named(vec![
        ("p", unlisted(4_000_000, 1)),
        ("q", unlisted(4_000_001, 1)),
        ("r", unlisted(4_000_000, 2)),
        ("ctl", EvalResult::Scalar(controller(1))),
    ]);
    for text in ["p == q", "p == ctl", "ctl == q"] {
        assert_eq!(
            shown(eval_str_finite(text, &names)),
            Err(unsupported(
                BinOp::Eq,
                "Enumeration",
                "an Enumeration of another type"
            )),
            "`{text}`"
        );
    }
    assert!(matches!(
        eval_str_finite("p == r", &names),
        Ok(EvalResult::Scalar(Value::Boolean(false)))
    ));
    assert!(matches!(
        eval_str_finite("p <> r", &names),
        Ok(EvalResult::Scalar(Value::Boolean(true)))
    ));
}

#[test]
fn every_ordering_on_reals_and_integers_is_unchanged() {
    assert_decided("x > 1.5", false);
    assert_decided("x >= 1.5", true);
    assert_decided("x < 1.5", false);
    assert_decided("x <= 1.5", true);
    assert_decided("n > x", true);
    assert_decided("2 <= 2.0", true);
    assert_decided("n / 2 >= 1", true);
    assert_decided("sqrt(x * 6) <= 3", true);
    // Signed zeros order as equal.
    assert_decided("-0.0 < 0.0", false);
    assert_decided("-0.0 >= 0.0", true);
    assert_decided("negZero <= zero and negZero >= zero", true);
    // 2^53 + 1 is converted to the nearest Real in a mixed ordering, and is exact otherwise.
    assert_decided("9007199254740993 > 9007199254740992.0", false);
    assert_decided("9007199254740993 > 9007199254740992", true);
    // The default evaluation orders a NaN as IEEE does; the strict one refuses the operand.
    assert!(matches!(
        eval_str("nanK >= nanK", &scope()),
        Ok(EvalResult::Scalar(Value::Boolean(false)))
    ));
    assert_eq!(
        shown(eval_str_finite("nanK >= nanK", &scope())),
        Err(ExprError::NonFinite { value: "NaN" })
    );
}

#[test]
fn the_rewrites_the_refusal_points_at_decide_what_the_equality_decided() {
    // A Boolean equality as connectives, over the whole truth table.
    for (left, right) in [(true, true), (true, false), (false, true), (false, false)] {
        let same = format!("({left} and {right}) or (not {left} and not {right})");
        assert_decided(&same, left == right);
        let differ = format!("({left} or {right}) and not ({left} and {right})");
        assert_decided(&differ, left != right);
    }
    // A Real against a value as two orderings, and against a tolerance.
    assert_decided("x >= 1.5 and x <= 1.5", true);
    assert_decided("x >= 1.6 and x <= 1.6", false);
    assert_decided("x < 1.6 or x > 1.6", true);
    assert_decided("abs(x - 1.5) <= 1e-9", true);
    assert_decided("abs(0.1 * 3 - 0.3) <= 1e-12", true);
    assert_decided("0.1 * 3 >= 0.3 and 0.1 * 3 <= 0.3", false);
}

/// Each rewrite the documentation and the migration note offer for a refused equality decides
/// what the equality decided before issue #1186, over a range that holds the values where a
/// wrong rewrite differs. What the equality decided is computed here in Rust, as the evaluator
/// computed it (a mixed pair promoted to `f64`, compared exactly).
#[test]
fn each_offered_rewrite_agrees_with_the_equality_it_replaces_over_a_range() {
    let decide = |text: &str, names: &Named| match eval_str_finite(text, names) {
        Ok(EvalResult::Scalar(Value::Boolean(value))) => value,
        other => panic!("`{text}` must decide: {other:?}"),
    };
    // `n / 2 == 1` over Integers: `n == 2` and the two orderings agree with it everywhere, and
    // the Integer division `div(n, 2) == 1` does not (it holds for 3).
    let mut division_differs = Vec::new();
    for n in -9_i64..=9 {
        let names = Named(vec![("n", EvalResult::Scalar(Value::Integer(n)))]);
        let was = n as f64 / 2.0 == 1.0;
        assert_eq!(decide("n == 2", &names), was, "n = {n}");
        assert_eq!(decide("n / 2 >= 1 and n / 2 <= 1", &names), was, "n = {n}");
        assert_eq!(decide("n / 2 < 1 or n / 2 > 1", &names), !was, "n = {n}");
        if decide("div(n, 2) == 1", &names) != was {
            division_differs.push(n);
        }
    }
    assert_eq!(division_differs, [3]);
    // `x == v` and `x <> v` over Reals, signed zeros and neighbouring values included, and a
    // mixed Integer and Real pair.
    let reals = [
        -2.5,
        -1.0,
        -0.0,
        0.0,
        f64::MIN_POSITIVE,
        0.3,
        0.1 * 3.0,
        1.0,
        1.5,
        f64::from_bits(1.5_f64.to_bits() + 1),
        2.0,
        f64::MAX,
    ];
    for x in reals {
        for v in reals {
            let names = Named(vec![
                ("x", EvalResult::Scalar(Value::Real(x))),
                ("v", EvalResult::Scalar(Value::Real(v))),
            ]);
            let was = x == v;
            assert_eq!(decide("x >= v and x <= v", &names), was, "{x:?}, {v:?}");
            assert_eq!(decide("x < v or x > v", &names), !was, "{x:?}, {v:?}");
        }
        for n in -2_i64..=2 {
            let names = Named(vec![
                ("x", EvalResult::Scalar(Value::Real(x))),
                ("n", EvalResult::Scalar(Value::Integer(n))),
            ]);
            let was = x == n as f64;
            assert_eq!(decide("x >= n and x <= n", &names), was, "{x:?}, {n}");
        }
    }
    // `a == b` and `a <> b` over Booleans.
    for a in [true, false] {
        for b in [true, false] {
            let names = Named(vec![
                ("a", EvalResult::Scalar(Value::Boolean(a))),
                ("b", EvalResult::Scalar(Value::Boolean(b))),
            ]);
            assert_eq!(
                decide("(a and b) or (not a and not b)", &names),
                a == b,
                "{a}, {b}"
            );
            assert_eq!(
                decide("(a or b) and not (a and b)", &names),
                a != b,
                "{a}, {b}"
            );
        }
    }
}

#[test]
fn an_equality_inside_a_larger_expression_is_refused_wherever_it_sits() {
    let real = unsupported(BinOp::Eq, "Real", "Real");
    for text in [
        // Neither connective skips an operand: there is no short-circuit to hide behind.
        "true or x == 1.5",
        "false and x == 1.5",
        "x == 1.5 or true",
        "not (x == 1.5)",
        "a and b or x == 1.5",
        // In a function argument, an array element, a subscript and a comprehension body.
        "size({x == 1.5}, 1) > 0",
        "{true, x == 1.5}[1]",
        "{1, 2}[integer(x)] == 1 and x == 1.5",
        "size({i * x == 1.5 for i in 1:3}, 1) > 0",
    ] {
        assert_eq!(
            shown(eval_str(text, &scope())),
            Err(real.clone()),
            "`{text}`"
        );
        assert_eq!(
            shown(eval_str_finite(text, &scope())),
            Err(real.clone()),
            "`{text}`"
        );
    }
    // The first refused node in evaluation order is the one reported.
    assert_eq!(
        shown(eval_str("a <> b and x == 1.5", &scope())),
        Err(unsupported(BinOp::Ne, "Boolean", "Boolean"))
    );
    // A comparison's Boolean result compared again.
    assert_eq!(
        shown(eval_str("(n == 2) == true", &scope())),
        Err(unsupported(BinOp::Eq, "Boolean", "Boolean"))
    );
}

#[test]
fn an_array_element_is_compared_by_its_kind_and_a_whole_array_is_no_operand() {
    // A subscripted element is a scalar of the array's element kind.
    assert_decided("{1, n, 3}[2] == 2", true);
    assert_decided("size(1:n)[1] <> 2", false);
    assert_refused("{1.5, 2.5}[1]", "1.5", "Real", "Real");
    assert_refused("{1, 2.5}[1]", "1", "Real", "Integer");
    assert_refused("{true, false}[1]", "a", "Boolean", "Boolean");
    assert_refused("fill(x, 2)[1]", "x", "Real", "Real");
    // An array is not a scalar operand of any operator, whatever its elements: there is no
    // element-wise or whole-array equality, before this rule and after it.
    let array_operand = ExprError::TypeError {
        expected: "a scalar operand",
        found: "array",
    };
    for text in [
        "{1, 2} == {1, 2}",
        "{1, 2} <> {1, 2}",
        "{1.5} == {1.5}",
        "{true} == {true}",
        "(1:3) == (1:3)",
        "{1, 2} == 1",
        "1 == {1, 2}",
        "fill(1, 2) == fill(1, 2)",
    ] {
        assert_eq!(
            shown(eval_str(text, &scope())),
            Err(array_operand.clone()),
            "`{text}`"
        );
        assert_eq!(
            shown(eval_str_finite(text, &scope())),
            Err(array_operand.clone()),
            "`{text}`"
        );
    }
    // An equality as a comprehension body builds a Boolean array for Integers only.
    assert!(matches!(
        eval_str("{i == 2 for i in 1:3}", &scope()),
        Ok(EvalResult::Array(_))
    ));
    assert_eq!(
        shown(eval_str("{i == 2.0 for i in 1:3}", &scope())),
        Err(unsupported(BinOp::Eq, "Integer", "Real"))
    );
}

#[test]
fn a_hand_built_tree_is_refused_as_a_parsed_one_is() {
    for (op, left, right, kinds) in [
        (
            BinOp::Eq,
            ExprAst::Real(1.0),
            ExprAst::Real(1.0),
            ("Real", "Real"),
        ),
        (
            BinOp::Ne,
            ExprAst::Bool(true),
            ExprAst::Bool(true),
            ("Boolean", "Boolean"),
        ),
        (
            BinOp::Eq,
            ExprAst::Str(Arc::from("K")),
            ExprAst::Str(Arc::from("K")),
            ("String", "String"),
        ),
        (
            BinOp::Ne,
            ExprAst::Int(1),
            ExprAst::Real(1.0),
            ("Integer", "Real"),
        ),
    ] {
        let tree = ExprAst::Binary(op, Box::new(left), Box::new(right));
        assert_eq!(
            shown(eval(&tree, &scope())),
            Err(unsupported(op, kinds.0, kinds.1)),
            "{tree:?}"
        );
    }
}

#[test]
fn the_refusal_reads_as_the_operator_and_both_kinds_and_is_the_same_on_every_evaluation() {
    let equal = eval_str("x == 1", &scope()).unwrap_err();
    assert_eq!(
        equal.to_string(),
        "`==` between Real and Integer is not a CDL parameter expression: `==` and `<>` \
         compare two Integers, or two values of one enumeration type"
    );
    let unequal = eval_str("a <> s", &scope()).unwrap_err();
    assert_eq!(
        unequal.to_string(),
        "`<>` between Boolean and String is not a CDL parameter expression: `==` and `<>` \
         compare two Integers, or two values of one enumeration type"
    );
    for _ in 0..3 {
        assert_eq!(eval_str("x == 1", &scope()).unwrap_err(), equal);
        assert_eq!(eval_str_finite("a <> s", &scope()).unwrap_err(), unequal);
    }
}

/// No operator reads a String any more, so its escapes are pinned on the value itself. `\"`,
/// `\\`, `\n` and `\t` are read as Modelica reads them. Any other escape keeps the character
/// after the backslash, so `\r` reads as `r` and the invalid `\q` as `q`, where Modelica reads
/// `\r` as a carriage return and has no `\q`: issue #1185 tracks that, and the last two cases
/// pin today's reading, not the intended one.
#[test]
fn string_escapes_are_read_as_the_lexer_reads_them_today() {
    for (written, read) in [
        (r#""K""#, "K"),
        (r#""""#, ""),
        (r#""a\"b""#, "a\"b"),
        (r#""a\\b""#, "a\\b"),
        (r#""\\""#, "\\"),
        (r#""a\nb""#, "a\nb"),
        (r#""a\tb""#, "a\tb"),
        (r#""\"!""#, "\"!"),
        (r#""a == b""#, "a == b"),
        (r#""a\rb""#, "arb"),
        (r#""a\qb""#, "aqb"),
    ] {
        let result = eval_str_finite(written, &scope());
        let Ok(EvalResult::Scalar(Value::String(value))) = &result else {
            panic!("{written} must evaluate to a String: {result:?}")
        };
        assert_eq!(value.as_ref(), read, "{written}");
    }
    assert!(matches!(
        eval_str(r#""a\" == "a""#, &scope()),
        Err(ExprError::Parse { .. })
    ));
}
