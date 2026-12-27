//! Integer and conversion notes: literal outputs through the same checked frame path.

use super::{
    CatalogPortKind, Engine, Json, ROOT, Value, boolean, connector, frame, json, loaded, one_block,
    parameter, real,
};
use Value::Integer as int;

const EXACT: i64 = 1 << 53;

// Supply explicit Integer bounds and pass each input as an Integer, never via a Real.
fn wide(path: &str, parameters: &[(&str, Value)]) -> Engine {
    let mut doc: Json = serde_json::from_slice(&one_block(path, parameters, None)).unwrap();
    for node in doc["@graph"].as_array_mut().unwrap() {
        if node["@type"] == "S231:IntegerInput" {
            node["S231:min"] = json!(i64::MIN);
            node["S231:max"] = json!(i64::MAX);
        }
    }
    let mut engine = Engine::new();
    let _ = engine.load_cxf(&serde_json::to_vec(&doc).unwrap()).unwrap();
    engine
}

fn check(
    engine: &mut Engine,
    step: usize,
    inputs: &[(&str, Value)],
    output: &str,
    expected: Value,
) {
    let got = frame(engine, step as f64, inputs, output);
    assert!(
        got.bit_eq(&expected),
        "{inputs:?} at {step}: {output} = {got:?}, expected {expected:?}"
    );
}

#[test]
fn signed_operations_wrap_at_the_last_representable_step() {
    const MAX: i64 = i64::MAX;
    const MIN: i64 = i64::MIN;
    for (path, parameters, cases) in [
        ("CDL.Integers.Abs", vec![], [(MIN + 1, MAX), (MIN, MIN)]),
        (
            "CDL.Integers.AddParameter",
            vec![("p", int(-1))],
            [(MIN + 1, MIN), (MIN, MAX)],
        ),
    ] {
        let mut engine = wide(path, &parameters);
        for (step, (u, y)) in cases.into_iter().enumerate() {
            check(&mut engine, step, &[("u", int(u))], "y", int(y));
        }
    }
    for (path, cases) in [
        ("CDL.Integers.Add", [(MAX - 1, 1, MAX), (MAX, 1, MIN)]),
        (
            "CDL.Integers.Multiply",
            [((1 << 62) - 1, 2, MAX - 1), (1 << 62, 2, MIN)],
        ),
        ("CDL.Integers.Subtract", [(7, 2, 5), (2, 7, -5)]),
    ] {
        let mut engine = wide(path, &[]);
        for (step, (a, b, y)) in cases.into_iter().enumerate() {
            check(
                &mut engine,
                step,
                &[("u1", int(a)), ("u2", int(b))],
                "y",
                int(y),
            );
        }
    }
}

#[test]
fn extrema_and_comparisons_keep_the_low_integer_bit() {
    let a = EXACT;
    let b = a + 1;
    for (name, expected) in [
        ("Max", [int(b), int(a), int(b)]),
        ("Min", [int(a), int(a), int(a)]),
        ("Equal", [boolean(false), boolean(true), boolean(false)]),
        ("Greater", [boolean(false), boolean(false), boolean(true)]),
        (
            "GreaterEqual",
            [boolean(false), boolean(true), boolean(true)],
        ),
        ("Less", [boolean(true), boolean(false), boolean(false)]),
        ("LessEqual", [boolean(true), boolean(true), boolean(false)]),
    ] {
        let mut engine = wide(&format!("CDL.Integers.{name}"), &[]);
        for (step, ((u1, u2), y)) in [(a, b), (a, a), (b, a)]
            .into_iter()
            .zip(expected)
            .enumerate()
        {
            check(
                &mut engine,
                step,
                &[("u1", int(u1)), ("u2", int(u2))],
                "y",
                y,
            );
        }
    }
    // A minimum rounded through Real could pass the positive cases above.
    let mut min = wide("CDL.Integers.Min", &[]);
    for (step, (left, right)) in [(-a, -b), (-b, -a)].into_iter().enumerate() {
        check(
            &mut min,
            step,
            &[("u1", int(left)), ("u2", int(right))],
            "y",
            int(-b),
        );
    }
}

#[test]
fn negative_thresholds_distinguish_equality_from_crossing() {
    for (name, expected) in [
        ("GreaterThreshold", [false, false, true]),
        ("GreaterEqualThreshold", [false, true, true]),
        ("LessThreshold", [true, false, false]),
        ("LessEqualThreshold", [true, true, false]),
    ] {
        let mut engine = loaded(&format!("CDL.Integers.{name}"), &[("t", int(-2))]);
        for (step, (u, y)) in [-3, -2, -1].into_iter().zip(expected).enumerate() {
            check(&mut engine, step, &[("u", int(u))], "y", boolean(y));
        }
    }
}

#[test]
fn weights_follow_slots_and_an_empty_sum_is_zero() {
    let mut empty = loaded("CDL.Integers.MultiSum", &[("nin", int(0))]);
    check(&mut empty, 0, &[], "y", int(0));
    let mut sum = loaded(
        "CDL.Integers.MultiSum",
        &[("nin", int(2)), ("k_1", int(3)), ("k_2", int(-1))],
    );
    for (step, (a, b, y)) in [(4, 7, 5), (7, 4, 17)].into_iter().enumerate() {
        check(
            &mut sum,
            step,
            &[("u_1", int(a)), ("u_2", int(b))],
            "y",
            int(y),
        );
    }
}

#[test]
fn middle_selector_routes_either_signed_branch() {
    let mut switch = loaded("CDL.Integers.Switch", &[]);
    for (step, (a, select, b, y)) in [
        (7, true, -2, 7),
        (7, false, -2, -2),
        (-2, true, 7, -2),
        (-2, false, 7, 7),
    ]
    .into_iter()
    .enumerate()
    {
        check(
            &mut switch,
            step,
            &[("u1", int(a)), ("u2", boolean(select)), ("u3", int(b))],
            "y",
            int(y),
        );
    }
}

#[test]
fn change_compares_first_to_seed_then_to_previous_input() {
    for (port, expected) in [
        ("y", [true, true, false, true]),
        ("up", [true, false, false, true]),
        ("down", [false, true, false, false]),
    ] {
        let mut engine = loaded("CDL.Integers.Change", &[("pre_u_start", int(2))]);
        for (step, (u, y)) in [5, 3, 3, 4].into_iter().zip(expected).enumerate() {
            check(&mut engine, step, &[("u", int(u))], port, boolean(y));
        }
    }
}

#[test]
fn counter_distinguishes_initial_levels_from_samples_and_prioritizes_reset() {
    let mut engine = loaded("CDL.Integers.OnCounter", &[("y_start", int(3))]);
    let levels = [
        "10", "10", "00", "10", "00", "11", "01", "11", "10", "00", "10", "11",
    ];
    for (step, (pair, y)) in levels
        .into_iter()
        .zip([3, 3, 3, 4, 4, 3, 3, 3, 3, 3, 4, 3])
        .enumerate()
    {
        let inputs = [
            ("trigger", boolean(pair.starts_with('1'))),
            ("reset", boolean(pair.ends_with('1'))),
        ];
        check(&mut engine, step, &inputs, "y", int(y));
    }

    // Same seed, but now t = 0 is a sample instant. Between instants the count holds.
    let mut sampled = sampled_counter();
    for (step, y) in [4, 4, 5, 5, 6].into_iter().enumerate() {
        check(
            &mut sampled,
            step,
            &[("reset", boolean(false))],
            "y",
            int(y),
        );
    }
}

fn sampled_counter() -> Engine {
    let bytes = one_block("CDL.Integers.OnCounter", &[("y_start", int(3))], None);
    let mut doc: Json = serde_json::from_slice(&bytes).unwrap();
    let graph = doc["@graph"].as_array_mut().unwrap();
    // Replace only the external trigger driver, keeping reset on the boundary.
    let trigger = format!("{ROOT}.trigger");
    graph.retain(|node| node["@id"] != trigger);
    let root = graph.iter_mut().find(|node| node["@id"] == ROOT).unwrap();
    root["S231:hasInput"] = json!([{"@id": format!("{ROOT}.reset")}]);
    let source = format!("{ROOT}.sample");
    root["S231:containsBlock"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id": source}));
    let output = format!("{source}.y");
    let period = format!("{source}.period");
    graph.push(json!({
        "@id": source,
        "@type": "http://example.org#Buildings.Controls.OBC.CDL.Logical.Sources.SampleTrigger",
        "S231:hasParameter": [{"@id": period}],
        "S231:hasInput": [],
        "S231:hasOutput": [{"@id": output}],
    }));
    graph.push(parameter(period, &real(2.0)));
    graph.push(connector(
        output,
        CatalogPortKind::Boolean,
        "Output",
        &[format!("{ROOT}.blk.trigger")],
    ));
    let mut engine = Engine::new();
    let _ = engine.load_cxf(&serde_json::to_vec(&doc).unwrap()).unwrap();
    engine
}

#[test]
fn boolean_mappings_can_reverse_numeric_order() {
    let mut integer = loaded(
        "CDL.Conversions.BooleanToInteger",
        &[("integerTrue", int(-3)), ("integerFalse", int(8))],
    );
    let mut decimal = loaded(
        "CDL.Conversions.BooleanToReal",
        &[("realTrue", real(-0.25)), ("realFalse", real(1.5))],
    );
    for (step, (u, i, r)) in [(false, 8, 1.5), (true, -3, -0.25)].into_iter().enumerate() {
        check(&mut integer, step, &[("u", boolean(u))], "y", int(i));
        check(&mut decimal, step, &[("u", boolean(u))], "y", real(r));
    }
}

#[test]
fn integer_conversion_preserves_portable_examples_but_wide_ties_choose_even() {
    let mut engine = wide("CDL.Conversions.IntegerToReal", &[]);
    // The first four inputs are the portable IntegerToReal reference.csv cases.
    for (step, (u, y)) in [
        (0, 0.0),
        (-7, -7.0),
        (2147483647, 2147483647.0),
        (-2147483648, -2147483648.0),
        (EXACT, 9007199254740992.0),
        (EXACT + 1, 9007199254740992.0),
        (EXACT + 2, 9007199254740994.0),
        (EXACT + 3, 9007199254740996.0),
        (-EXACT - 1, -9007199254740992.0),
        (-EXACT - 3, -9007199254740996.0),
    ]
    .into_iter()
    .enumerate()
    {
        check(&mut engine, step, &[("u", int(u))], "y", real(y));
    }
}

#[test]
fn binary64_offset_rounds_before_floor_or_ceiling() {
    let mut engine = loaded("CDL.Conversions.RealToInteger", &[]);
    for (step, (u, y)) in [
        (0.0, 0),
        (-0.4900000596044956, 0),
        (3.5, 4),
        (0.4999999999999999, 0),
        (0.49999999999999994, 1),
        (0.5, 1),
        (0.5000000000000001, 1),
        (-0.4999999999999999, 0),
        (-0.49999999999999994, -1),
        (-0.5, -1),
        (-0.5000000000000001, -1),
        (2.4999999999999996, 2),
        (2.5, 3),
        (2.5000000000000004, 3),
        (-2.4999999999999996, -2),
        (-2.5, -3),
        (-2.5000000000000004, -3),
        (-0.0, 0),
        (-3.5, -4),
        // Adjacent binary64 inputs straddling each end of the signed Integer range.
        (9_223_372_036_854_774_784.0, i64::MAX - 1023),
        (9_223_372_036_854_775_808.0, i64::MAX),
        (-9_223_372_036_854_775_808.0, i64::MIN),
        (-9_223_372_036_854_777_856.0, i64::MIN),
    ]
    .into_iter()
    .enumerate()
    {
        check(&mut engine, step, &[("u", real(u))], "y", int(y));
    }
}
