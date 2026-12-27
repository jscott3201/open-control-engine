//! A conditional guard is any Boolean parameter expression the parameter evaluator reads
//! (issue #1156).
//!
//! CDL §7.7.4 removes an instance with an `if` clause whose condition is a Boolean parameter
//! expression. §7.7.1 limits it to `and`, `or`, `not` and `fill(..)` over Booleans, and to the
//! basic arithmetic (printed `+, -, *, -` in the published text, whose source lists `/`), the
//! relations `> >= < <= == <>` and the functions of Table 7.2 over Reals and Integers. Each such
//! form below is decided both ways, through the importer, on a composite whose conditional
//! constant `cond` is kept or pruned. So are the two forms the evaluator reads beyond that text
//! (enumeration equality and the bare constants), each marked where it is pinned. `==` and `<>`
//! otherwise compare two Integers only: with a Boolean, String or Real operand they are refused
//! (issue #1186; `equality_operand_kinds` holds every such form, in a guard and in a binding),
//! so a Real result is tested here with orderings. Each form
//! outside the language, each name the scope does not ground and each guard that cannot be
//! decided is refused with a typed diagnostic on `cond`, and the parse and evaluation bounds hold
//! at their boundaries. The literals and spellings at their edges are in
//! `conditional_guard_literals`.

use oce_cxf::CxfError;
use oce_diag::DiagCode;
use serde_json::json;

use crate::guard_documents::*;
use Decision::{Kept, Pruned};

#[test]
fn boolean_literals_parameters_and_their_connectives_are_decided() {
    assert_decisions(&[
        ("true", Kept),
        ("false", Pruned),
        ("a", Kept),
        ("b", Pruned),
        ("not a", Pruned),
        ("!b", Kept),
        ("a and b", Pruned),
        ("a or b", Kept),
        ("not (a and b)", Kept),
        ("!(a or b)", Pruned),
        // `not` binds tighter than `and`, and `and` tighter than `or` (Modelica precedence).
        ("not a and b", Pruned),
        ("b and a or a", Kept),
        ("b and (a or a)", Pruned),
        // Boolean equality and its negation, written with the connectives §7.7.1 gives (`a == b`
        // and `a <> b` are refused, issue #1186).
        ("(a and b) or (not a and not b)", Pruned),
        ("(a and a) or (not a and not a)", Kept),
        ("(a or b) and not (a and b)", Kept),
    ]);
}

#[test]
fn relations_over_integer_and_real_parameters_are_decided() {
    assert_decisions(&[
        ("n > 1", Kept),
        ("n >= 3", Pruned),
        ("n < 2", Pruned),
        ("n <= 2", Kept),
        ("n == 2", Kept),
        ("n <> 2", Pruned),
        ("n != 2", Pruned),
        ("x > 1.5", Pruned),
        ("x >= 1.5", Kept),
        ("x < 1.5", Pruned),
        ("x <= 1.5", Kept),
        // A Real against a value: two orderings, or a tolerance (`x == 1.5` is refused, issue
        // #1186).
        ("x >= 1.5 and x <= 1.5", Kept),
        ("x < 1.5 or x > 1.5", Pruned),
        ("abs(x - 1.5) <= 1e-9", Kept),
        // Mixed Integer and Real operands order as Reals.
        ("n > x", Kept),
        ("x < n", Kept),
        ("n >= 2.0", Kept),
        ("n > 2.0", Pruned),
        // A relation on either side of a connective.
        ("n > 1 and x < 1", Pruned),
        ("n > 1 or x < 1", Kept),
    ]);
}

#[test]
fn arithmetic_on_parameters_and_literals_is_decided() {
    assert_decisions(&[
        ("n + 1 == 3", Kept),
        ("n - 3 < 0", Kept),
        ("n * x >= 3 and n * x <= 3", Kept),
        // `/` is a Real quotient for Integer operands too.
        ("n / 4 > 0.4", Kept),
        ("-n < 0", Kept),
        ("-x > -1", Pruned),
        ("2 * (n + x) >= 7", Kept),
        ("2 * (n + x) > 7", Pruned),
        ("n + n * n == 6", Kept),
        // The bare constant names the evaluator reads, beyond the CDL text: issue #1184 decides
        // which spellings stay, and that a declared parameter of the same name wins.
        ("pi > 3.14", Kept),
        ("small < eps", Kept),
    ]);
}

#[test]
fn every_scalar_function_of_table_seven_two_is_decided() {
    assert_decisions(&[
        ("abs(-n) == 2", Kept),
        ("abs(x - 2) < 0.5", Pruned),
        ("sign(x - 2) == -1", Kept),
        ("sqrt(x * 6) >= 3 and sqrt(x * 6) <= 3", Kept),
        ("div(n + 3, 2) == 2", Kept),
        ("div(-7, 2) == -3", Kept),
        ("mod(-3, 2) == 1", Kept),
        ("rem(-3, 2) == -1", Kept),
        ("mod(x, 1) >= 0.5 and mod(x, 1) <= 0.5", Kept),
        ("rem(-x, 1) >= -0.5 and rem(-x, 1) <= -0.5", Kept),
        ("ceil(x) >= 2 and ceil(x) <= 2", Kept),
        ("floor(x) >= 2", Pruned),
        ("floor(x) >= 1 and floor(x) <= 1", Kept),
        ("integer(x) == 1", Kept),
        ("min(n, x) >= x and min(n, x) <= x", Kept),
        ("max(n, x) >= n and max(n, x) <= n", Kept),
        ("max(n, x) > n", Pruned),
    ]);
}

#[test]
fn the_array_functions_of_table_seven_two_are_decided_on_scalar_results() {
    assert_decisions(&[
        ("sum({1, 2, n}) == 5", Kept),
        ("sum(i for i in 1:n) == 3", Kept),
        ("sum(i * x for i in 1:n) > 5", Pruned),
        ("min({n, 3, 4}) == 2", Kept),
        ("max(1:n) == 2", Kept),
        ("size({1, 2, 3}, 1) == 3", Kept),
        ("size(fill(x, n), 1) == n", Kept),
        ("sum(cat(1, {1}, fill(1, n))) == 3", Kept),
        ("{1, n, 3}[2] == 2", Kept),
        ("size(1:n)[1] == 2", Kept),
    ]);
}

#[test]
fn enumeration_comparisons_are_decided_written_either_way_round() {
    // Beyond the §7.7.1 text, and what the reference G36 library's guards are written in.
    let pi = format!("{CDL_TYPES}.SimpleController.PI");
    let p = format!("{CDL_TYPES}.SimpleController.P");
    let water = format!("{G36_TYPES}.HeatingCoil.WaterBased");
    assert_decisions(&[
        (&format!("ctl == {pi}"), Kept),
        (&format!("{pi} == ctl"), Kept),
        (&format!("ctl <> {p}"), Kept),
        (&format!("{p} != ctl"), Kept),
        (&format!("ctl == {p}"), Pruned),
        // Two parameters of one enumeration type, and two literals.
        ("ctl == ctl2", Kept),
        ("ctl <> ctl2", Pruned),
        (&format!("{p} == {pi}"), Pruned),
        // Beside the other forms.
        (&format!("heat == {water} and n > 1"), Kept),
        (&format!("(heat <> {water}) or (ctl == {p})"), Pruned),
    ]);
}

#[test]
fn a_string_is_lexed_and_no_guard_compares_one() {
    // String `==` and `<>` are legal Modelica that §7.7.1 does not give a String parameter:
    // refused since issue #1186, as a comparison the evaluator reached, not as a parse error.
    for (guard, op) in [
        (r#"s == "ab!""#, "=="),
        (r#"s <> "ab""#, "<>"),
        // The `!` inside a literal is text and the `!=` outside it is `<>` (the respelling
        // itself is pinned in the reader's unit tests: no guard can show a String's content).
        (r#""!" == "not ""#, "=="),
        (r#""!" != "!""#, "<>"),
        (r#"s != "a!=b""#, "<>"),
    ] {
        assert_eq!(
            refusal(guard),
            equality_refusal(op, "String", "String"),
            "{guard}"
        );
    }
}

#[test]
fn an_if_expression_and_functions_outside_table_seven_two_do_not_parse() {
    for guard in [
        "if a then b else a",
        "exp(x) > 1",
        "log(x) > 0",
        "der(x) > 0",
        "pre(a)",
        "edge(a)",
        "initial()",
        "Modelica.Math.exp(x) > 1",
        "noEvent(a)",
    ] {
        let refusal = refusal(guard);
        assert_eq!(refusal.len(), 1, "{guard}: {refusal:?}");
        assert_eq!(
            refusal[0].0,
            DiagCode::ConditionalGuardUnsupported,
            "{guard}"
        );
        assert!(
            refusal[0]
                .1
                .starts_with("conditional guard did not parse: "),
            "{guard}: {}",
            refusal[0].1
        );
    }
}

#[test]
fn a_name_the_owner_does_not_ground_is_refused_at_each_occurrence() {
    let unknown = |name: &str| {
        (
            DiagCode::ConditionalGuardUnknownParameter,
            format!("conditional guard references unknown parameter `{name}`"),
        )
    };
    // The block's own output, the model clock, and a parameter of another block.
    assert_eq!(refusal("time > 0"), [unknown("time")]);
    assert_eq!(refusal("y > 0 and n > 1"), [unknown("y")]);
    assert_eq!(refusal("k > 0"), [unknown("k")]);
    // Every occurrence, whatever the operator (a refusal list is sorted, so `u` twice first).
    assert_eq!(
        refusal("u + v > w or not u"),
        [unknown("u"), unknown("u"), unknown("v"), unknown("w")]
    );
    assert_eq!(refusal("abs(u) > min(v, n)"), [unknown("u"), unknown("v")]);
    // A comprehension's iterator is bound in its body only.
    assert_eq!(
        refusal("sum(i for i in 1:n) == 3 and i > 0"),
        [unknown("i")]
    );
    assert_eq!(refusal("sum(j for i in 1:n) > 0"), [unknown("j")]);
    assert_eq!(refusal("sum(i for i in 1:i) > 0"), [unknown("i")]);
}

#[test]
fn a_guard_that_is_not_a_boolean_scalar_is_refused_naming_its_kind() {
    let not_boolean = |kind: &str| {
        vec![(
            DiagCode::ConditionalGuardUnsupported,
            format!("conditional guard evaluated to {kind}, not a Boolean"),
        )]
    };
    assert_eq!(refusal("n"), not_boolean("an Integer"));
    assert_eq!(refusal("n + 1"), not_boolean("an Integer"));
    assert_eq!(refusal("x * 2"), not_boolean("a Real"));
    assert_eq!(refusal("abs(x)"), not_boolean("a Real"));
    assert_eq!(refusal("s"), not_boolean("a String"));
    assert_eq!(refusal("ctl"), not_boolean("an enumeration value"));
    assert_eq!(
        refusal(&format!("{CDL_TYPES}.SimpleController.P")),
        not_boolean("an enumeration value")
    );
    assert_eq!(
        refusal("{a, b}"),
        vec![(
            DiagCode::ConditionalGuardUnsupported,
            "conditional guard evaluated to an array, not a Boolean".to_owned()
        )]
    );
}

#[test]
fn a_guard_that_fails_to_evaluate_is_refused_with_the_evaluator_reason() {
    for (guard, reason) in [
        // Operands of the wrong kind: Boolean arithmetic and ordering, an ordered enumeration.
        ("a + 1 == 2", "type error"),
        ("a < b", "type error"),
        ("ctl > ctl2", "type error"),
        ("s > 1", "type error"),
        ("not n", "type error"),
        // Domain, division and range failures.
        ("sqrt(-x) > 0", "domain"),
        ("div(n, 0) == 0", "division by zero"),
        ("1 / (n - 2) > 0", "non-finite"),
        ("9223372036854775807 + n > 0", "overflow"),
        ("{1, 2}[n + 1] == 0", "out of bounds"),
        ("min({n}[1:0]) > 0", "did not parse"),
    ] {
        let refusal = refusal(guard);
        assert_eq!(refusal.len(), 1, "{guard}: {refusal:?}");
        assert_eq!(
            refusal[0].0,
            DiagCode::ConditionalGuardUnsupported,
            "{guard}"
        );
        assert!(
            refusal[0]
                .1
                .starts_with("conditional guard failed to evaluate: ")
                || refusal[0]
                    .1
                    .starts_with("conditional guard did not parse: "),
            "{guard}: {}",
            refusal[0].1
        );
        assert!(
            refusal[0].1.to_lowercase().contains(reason),
            "{guard}: `{}` does not name `{reason}`",
            refusal[0].1
        );
    }
}

#[test]
fn comparing_two_enumeration_types_is_refused_wherever_it_is_written() {
    // Refused by the evaluator since issue #1192 (this reader had its own check before, for a
    // name or a literal on each side), naming the operator and each type by its canonical path.
    let heating = format!("{G36_TYPES}.HeatingCoil");
    let cooling = format!("{G36_TYPES}.CoolingCoil");
    let controller = format!("{CDL_TYPES}.SimpleController");
    let water_cooling = format!("{cooling}.WaterBased");
    for (guard, op, left, right) in [
        (format!("heat == {water_cooling}"), "==", &heating, &cooling),
        (format!("{water_cooling} == heat"), "==", &cooling, &heating),
        ("heat <> cool".to_owned(), "<>", &heating, &cooling),
        ("cool != heat".to_owned(), "<>", &cooling, &heating),
        (
            format!("a and (ctl == {water_cooling})"),
            "==",
            &controller,
            &cooling,
        ),
        (
            format!("{controller}.P == {water_cooling}"),
            "==",
            &controller,
            &cooling,
        ),
        // The same members, `WaterBased` of each type: the ordinals agreeing decides nothing.
        (
            format!("{heating}.WaterBased == {water_cooling}"),
            "==",
            &heating,
            &cooling,
        ),
    ] {
        assert_eq!(
            refusal(&guard),
            equality_refusal(op, left, right),
            "{guard}"
        );
    }
}

#[test]
fn an_enumeration_literal_is_checked_as_a_parameter_value_is() {
    // Not a member of its class.
    assert_eq!(
        refusal(&format!("heat == {G36_TYPES}.HeatingCoil.Steam")),
        [(
            DiagCode::UnknownEnumLiteral,
            format!("unknown guard enum literal `{G36_TYPES}.HeatingCoil.Steam`")
        )]
    );
    // An unknown G36 type, and a known enumeration under a non-canonical path (issue #762).
    assert_eq!(
        refusal(&format!("heat == {G36_TYPES}.Heater.WaterBased"))[0].0,
        DiagCode::UnknownEnumType
    );
    let short = refusal("heat == HeatingCoil.WaterBased");
    assert_eq!(short.len(), 1, "{short:?}");
    assert_eq!(short[0].0, DiagCode::UnknownEnumType);
    assert!(
        short[0]
            .1
            .contains(&format!("write `{G36_TYPES}.HeatingCoil.WaterBased`")),
        "{}",
        short[0].1
    );
    // Any other dotted name, such as another block's connector or parameter, is read as an
    // enumeration literal too, and refused naming it.
    let dotted = |name: &str| {
        (
            DiagCode::ConditionalGuardUnsupported,
            format!(
                "conditional guard reads `{name}`, which is neither a bare name of its owner's \
                 parameters nor a literal of a known enumeration type"
            ),
        )
    };
    assert_eq!(refusal("blk.y > 0"), [dotted("blk.y")]);
    assert_eq!(refusal("blk.k == 1 and a"), [dotted("blk.k")]);
}

#[test]
fn a_declared_parameter_with_no_scalar_value_is_named_as_one() {
    // `arr` is an array, `bad` does not ground and `n` grounds: the guard names the first two
    // as declared parameters with no scalar value, where an undeclared name is unknown.
    let mut declared = literal_declarations();
    declared.push(("arr", "S231:Real".to_owned(), json!("{1, 2}")));
    declared.push(("bad", "S231:Real".to_owned(), json!("sqrt(-x)")));
    let doc = guarded_over(declared, "size(arr, 1) == 2 and bad > 0 and n > 1 and nope");
    let Err(CxfError::Validation { 0: diagnostics, .. }) = import(&doc) else {
        panic!("expected a refusal");
    };
    let cond = format!("{MODEL}.cond");
    let on_cond: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.subject.as_deref() == Some(cond.as_str()))
        .map(|d| (d.code, d.message.clone()))
        .collect();
    let no_value = |name: &str| {
        (
            DiagCode::ConditionalGuardUnknownParameter,
            format!(
                "conditional guard references parameter `{name}`, which has no scalar value at \
                 load (an array, a declaration with no value, or one that did not ground)"
            ),
        )
    };
    assert_eq!(
        on_cond,
        [
            no_value("arr"),
            no_value("bad"),
            (
                DiagCode::ConditionalGuardUnknownParameter,
                "conditional guard references unknown parameter `nope`".to_owned()
            ),
        ],
        "{diagnostics:?}"
    );
}

#[test]
fn guard_nesting_is_bounded_at_the_parser_depth() {
    let nested = |levels: usize| format!("{}a{}", "(".repeat(levels), ")".repeat(levels));
    assert_eq!(decided(&nested(31)), Kept);
    let refusal = refusal(&nested(32));
    assert_eq!(refusal.len(), 1, "{refusal:?}");
    assert_eq!(
        refusal[0],
        (
            DiagCode::ConditionalGuardUnsupported,
            "conditional guard did not parse: expression nesting exceeds the supported depth (64)"
                .to_owned()
        )
    );
}

#[test]
fn guard_size_is_bounded_at_the_parser_node_count() {
    // `n` operands of a chain build `2n - 1` nodes: 2,048 build 4,095, 2,049 build 4,097.
    let chain = |operands: usize| vec!["a"; operands].join(" and ");
    assert_eq!(decided(&chain(2048)), Kept);
    let refusal = refusal(&chain(2049));
    assert_eq!(refusal.len(), 1, "{refusal:?}");
    assert_eq!(
        refusal[0],
        (
            DiagCode::ConditionalGuardUnsupported,
            "conditional guard did not parse: expression exceeds the supported node count (4096)"
                .to_owned()
        )
    );
}

#[test]
fn guard_evaluation_is_bounded_by_the_document_work_budget() {
    // The declarations are JSON literals, so the guard's source and evaluation are the
    // document's only work: a budget of exactly that work decides it, one unit less refuses it
    // while it evaluates (its source is paid for first).
    let guard = "sum(i * x for i in 1:200) > 0 and n > 1";
    let doc = guarded_over(literal_declarations(), guard);
    let cost = oce_expr::with_eval_budget(1 << 20, || {
        assert_eq!(import(&doc).expect("decided").blocks.len(), 2);
        (1 << 20) - oce_expr::eval_fuel_remaining().expect("metered")
    });
    assert!(cost > guard.len() as u64, "evaluation spends work: {cost}");
    oce_expr::with_eval_budget(cost, || {
        assert_eq!(import(&doc).expect("decided").blocks.len(), 2);
        assert_eq!(oce_expr::eval_fuel_remaining(), Some(0));
    });
    let refusal = oce_expr::with_eval_budget(cost - 1, || match import(&doc) {
        Err(CxfError::Validation { 0: diagnostics, .. }) => diagnostics,
        other => panic!("expected a refusal, got {other:?}"),
    });
    assert_eq!(refusal.len(), 1, "{refusal:?}");
    assert_eq!(refusal[0].code, DiagCode::ConditionalGuardUnsupported);
    assert_eq!(
        refusal[0].message,
        format!(
            "conditional guard failed to evaluate: expression too expensive: evaluation exceeds \
             the supported work budget ({} units)",
            cost - 1
        )
    );
}

#[test]
fn an_array_past_the_evaluator_cap_is_refused_before_it_is_built() {
    let refusal = refusal("size(1:1048577, 1) > 0");
    assert_eq!(refusal.len(), 1, "{refusal:?}");
    assert_eq!(refusal[0].0, DiagCode::ConditionalGuardUnsupported);
    assert!(
        refusal[0]
            .1
            .starts_with("conditional guard failed to evaluate: "),
        "{}",
        refusal[0].1
    );
}
