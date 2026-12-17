//! A conditional guard is any Boolean parameter expression CDL allows (issue #1156).
//!
//! CDL §7.7.4 removes an instance with an `if` clause whose condition is a Boolean parameter
//! expression; §7.7.1 lists the operators (`and`, `or`, `not`; `+ - * /`; `> >= < <= == <>`) and
//! Table 7.2 the functions. Each accepted form below is decided both ways, through the importer,
//! on a composite whose conditional constant `cond` is kept or pruned; each form outside CDL, each
//! name the scope does not ground and each guard that cannot be decided is refused with a typed
//! diagnostic on `cond`; and the parse and evaluation bounds hold at their boundaries.

use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value as JsonValue, json};

const MODEL: &str = "http://example.org#Guarded";
const CDL_TYPES: &str = "Buildings.Controls.OBC.CDL.Types";
const G36_TYPES: &str = "Buildings.Controls.OBC.ASHRAE.G36.Types";

/// What the importer decided about `cond`.
#[derive(Debug, PartialEq, Eq)]
enum Decision {
    Kept,
    Pruned,
}

/// The root's declarations written as JSON literals, whose grounding spends no work: Booleans
/// `a` (true) and `b` (false), Integer `n` (2) and Real `x` (1.5).
fn literal_declarations() -> Vec<(&'static str, String, JsonValue)> {
    vec![
        ("a", "S231:Boolean".to_owned(), json!(true)),
        ("b", "S231:Boolean".to_owned(), json!(false)),
        ("n", "S231:Integer".to_owned(), json!(2)),
        ("x", "S231:Real".to_owned(), json!(1.5)),
    ]
}

/// The root's declarations every case reads: [`literal_declarations`], String `s` (`ab!`), and
/// enumerations `ctl` (SimpleController.PI), `ctl2` (SimpleController.PI), `heat` (G36
/// HeatingCoil.WaterBased) and `cool` (G36 CoolingCoil.WaterBased).
fn declarations() -> Vec<(&'static str, String, JsonValue)> {
    let enumeration = |class: &str, literal: &str| {
        (
            format!("http://example.org#{class}"),
            json!(format!("{class}.{literal}")),
        )
    };
    let (ctl_type, ctl) = enumeration(&format!("{CDL_TYPES}.SimpleController"), "PI");
    let (heat_type, heat) = enumeration(&format!("{G36_TYPES}.HeatingCoil"), "WaterBased");
    let (cool_type, cool) = enumeration(&format!("{G36_TYPES}.CoolingCoil"), "WaterBased");
    let mut declared = literal_declarations();
    declared.extend([
        ("s", "S231:String".to_owned(), json!("\"ab!\"")),
        ("ctl", ctl_type.clone(), ctl.clone()),
        ("ctl2", ctl_type, ctl),
        ("heat", heat_type, heat),
        ("cool", cool_type, cool),
    ]);
    declared
}

/// The root `Guarded` declaring [`declarations`], an unconditional constant `blk` driving the
/// root output, and a constant `cond` conditional on `guard`.
fn guarded(guard: &str) -> JsonValue {
    guarded_over(declarations(), guard)
}

/// [`guarded`] over the root declarations `declared`.
fn guarded_over(declared: Vec<(&'static str, String, JsonValue)>, guard: &str) -> JsonValue {
    let mut graph = vec![json!({
        "@id": MODEL,
        "@type": "S231:Block",
        "S231:hasParameter": declared
            .iter()
            .map(|(name, ..)| json!({ "@id": format!("{MODEL}.{name}") }))
            .collect::<Vec<_>>(),
        "S231:containsBlock": [
            { "@id": format!("{MODEL}.blk") },
            { "@id": format!("{MODEL}.cond") }
        ],
        "S231:hasOutput": { "@id": format!("{MODEL}.out") }
    })];
    for (name, datatype, value) in declared {
        graph.push(json!({
            "@id": format!("{MODEL}.{name}"),
            "@type": "S231:Parameter",
            "S231:isOfDataType": { "@id": datatype },
            "S231:value": value
        }));
    }
    for name in ["blk", "cond"] {
        let mut block = json!({
            "@id": format!("{MODEL}.{name}"),
            "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant",
            "S231:hasParameter": { "@id": format!("{MODEL}.{name}.k") },
            "S231:hasOutput": { "@id": format!("{MODEL}.{name}.y") }
        });
        let mut output = json!({
            "@id": format!("{MODEL}.{name}.y"),
            "@type": "S231:RealOutput",
            "S231:isOfDataType": { "@id": "S231:Real" }
        });
        if name == "cond" {
            block["S231:isConditionalComponent"] = json!(true);
            block["S231:conditionalExpression"] = json!(guard);
        } else {
            output["S231:isConnectedTo"] = json!({ "@id": format!("{MODEL}.out") });
        }
        graph.push(block);
        graph.push(json!({ "@id": format!("{MODEL}.{name}.k"), "S231:value": 1.0 }));
        graph.push(output);
    }
    graph.push(json!({
        "@id": format!("{MODEL}.out"),
        "@type": "S231:RealOutput",
        "S231:isOfDataType": { "@id": "S231:Real" }
    }));
    json!({ "@context": { "S231": "http://data.ashrae.org/S231#" }, "@graph": graph })
}

fn import(doc: &JsonValue) -> Result<oce_model::ModelGraph, CxfError> {
    let bytes = serde_json::to_vec(doc).expect("serialize fixture");
    import_cxf(&bytes, &ResolveOptions::default()).map(|(graph, report)| {
        assert!(report.is_empty(), "no warning: {:?}", report.diagnostics);
        graph
    })
}

/// The guard's decision, panicking with the diagnostics on a refusal.
fn decided(guard: &str) -> Decision {
    match import(&guarded(guard)) {
        Ok(graph) if graph.blocks.len() == 2 => Decision::Kept,
        Ok(graph) if graph.blocks.len() == 1 => Decision::Pruned,
        Ok(graph) => panic!("{guard}: {} blocks", graph.blocks.len()),
        Err(error) => panic!("{guard}: refused {error:?}"),
    }
}

/// The guard's refusal, every diagnostic on `cond`, panicking when it is decided.
fn refused(guard: &str) -> Vec<Diagnostic> {
    match import(&guarded(guard)) {
        Err(CxfError::Validation(diagnostics)) => {
            let cond = format!("{MODEL}.cond");
            for diagnostic in &diagnostics {
                assert_eq!(
                    diagnostic.subject.as_deref(),
                    Some(cond.as_str()),
                    "{guard}: {diagnostic:?}"
                );
            }
            diagnostics
        }
        other => panic!("{guard}: expected a refusal, got {other:?}"),
    }
}

/// The refusal's codes and messages, in order.
fn refusal(guard: &str) -> Vec<(DiagCode, String)> {
    refused(guard)
        .into_iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.message))
        .collect()
}

/// Assert each guard decides as expected, and its negation the other way.
fn assert_decisions(cases: &[(&str, Decision)]) {
    for (guard, expected) in cases {
        assert_eq!(decided(guard), *expected, "{guard}");
        let opposite = match expected {
            Decision::Kept => Decision::Pruned,
            Decision::Pruned => Decision::Kept,
        };
        assert_eq!(
            decided(&format!("not ({guard})")),
            opposite,
            "not ({guard})"
        );
    }
}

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
        ("a == b", Pruned),
        ("a <> b", Kept),
        ("a != b", Kept),
        ("(a or b) == true", Kept),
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
        ("x == 1.5", Kept),
        // Mixed Integer and Real operands compare as Reals.
        ("n > x", Kept),
        ("x < n", Kept),
        ("n == 2.0", Kept),
        // A relation on either side of a connective, and relations chained through `==`.
        ("n > 1 and x < 1", Pruned),
        ("n > 1 or x < 1", Kept),
        ("(n > 1) == (x > 1)", Kept),
    ]);
}

#[test]
fn arithmetic_on_parameters_and_literals_is_decided() {
    assert_decisions(&[
        ("n + 1 == 3", Kept),
        ("n - 3 < 0", Kept),
        ("n * x == 3", Kept),
        // `/` is a Real quotient for Integer operands too.
        ("n / 4 > 0.4", Kept),
        ("-n < 0", Kept),
        ("-x > -1", Pruned),
        ("2 * (n + x) == 7", Kept),
        ("n + n * n == 6", Kept),
        // The CDL constants.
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
        ("sqrt(x * 6) == 3", Kept),
        ("div(n + 3, 2) == 2", Kept),
        ("div(-7, 2) == -3", Kept),
        ("mod(-3, 2) == 1", Kept),
        ("rem(-3, 2) == -1", Kept),
        ("mod(x, 1) == 0.5", Kept),
        ("ceil(x) == 2", Kept),
        ("floor(x) == 2", Pruned),
        ("integer(x) == 1", Kept),
        ("min(n, x) == x", Kept),
        ("max(n, x) == n", Kept),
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
fn string_comparisons_are_decided_and_a_negation_inside_a_string_is_text() {
    assert_decisions(&[
        (r#"s == "ab!""#, Kept),
        (r#"s <> "ab""#, Kept),
        // Respelling the `!` inside the literal would make these `"not " == "not "`.
        (r#""!" == "not ""#, Pruned),
        (r#""!" != "!""#, Pruned),
    ]);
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
        ("n == a", "type error"),
        ("s == 1", "type error"),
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
    let mismatch = (
        DiagCode::ConditionalGuardUnsupported,
        "guard compares values of two different enumeration types".to_owned(),
    );
    let water_cooling = format!("{G36_TYPES}.CoolingCoil.WaterBased");
    for guard in [
        format!("heat == {water_cooling}"),
        format!("{water_cooling} == heat"),
        "heat <> cool".to_owned(),
        "cool != heat".to_owned(),
        format!("a and (ctl == {water_cooling})"),
        format!("{CDL_TYPES}.SimpleController.P == {water_cooling}"),
    ] {
        assert_eq!(refusal(&guard), std::slice::from_ref(&mismatch), "{guard}");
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
    // Any other dotted name: a connector of another block reads as an unknown type.
    assert_eq!(
        refusal("blk.y > 0"),
        [(
            DiagCode::ConditionalGuardUnsupported,
            "unsupported guard enum type `blk`".to_owned()
        )]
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
        Err(CxfError::Validation(diagnostics)) => diagnostics,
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

#[test]
fn a_guard_is_decided_alike_on_every_load_and_in_every_spelling_of_its_operators() {
    // `!`/`not` and `!=`/`<>` are one guard, and the decision does not move between loads.
    let spellings = [
        "!(n != 2) and !b",
        "not (n <> 2) and not b",
        "not(n<>2)and not b",
        "\tnot\n(n <> 2)\r\nand not b ",
    ];
    for guard in spellings {
        for _ in 0..3 {
            assert_eq!(decided(guard), Kept, "{guard:?}");
        }
    }
}
