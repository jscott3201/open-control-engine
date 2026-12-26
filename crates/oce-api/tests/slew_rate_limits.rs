//! What each path into the engine does with a slew rate or a time constant outside the limits of
//! its source (issue #1338). `LimitSlewRate` and `Ramp` declare the same three limits:
//! `raisingSlewRate` at least `1e-37`, `fallingSlewRate` at most `-1e-37`, `Td` at least `1e-15`.
//!
//! Before, `LimitSlewRate` loaded a rate of the wrong sign without a finding and moved its output
//! by `1e-13` per second, a controller that stands still.
//!
//! | Path | Outside its limit | NaN or infinite |
//! | --- | --- | --- |
//! | A CXF file | `parameter-out-of-range` | `non-finite-parameter`, from the resolver |
//! | A model built in code (`src/tests/slew_rate_model_tests.rs`) | `parameter-out-of-range` | `non-finite-parameter`, from the load gate |
//! | `Engine::set_param` | `OcError::ParamRange` | `OcError::ParamRange` |
//! | A compiled program | accepted, and the block runs on the limit | `BlobError::NonFiniteParameter` |
//!
//! No engine writes a program with such a value, because the model it comes from does not load; the
//! programs here are assembled in the test. A program compiled before the rules changed carries
//! another hash for the class and is refused by it.
//!
//! A `Td` that the model leaves out takes a multiple of `raisingSlewRate`, and for `LimitSlewRate`
//! that value is held to the limit too.

use crate::blob_image::Image;
use crate::blob_models::{class, input, inst, out, refusal};
use crate::parameter_documents::{
    Param, Shape, Values, document, loaded, outputs_driven, param, refusal_codes, typed, value,
};

use oce_api::{Engine, OcError, Value};
use oce_graph::blob::{BlobError, decode};
use oce_graph::{EvalContext, eval_tick};

const LIMITER: &str = "CDL.Reals.LimitSlewRate";
const RAMP: &str = "CDL.Reals.Ramp";
const OUT_OF_RANGE: &str = "parameter-out-of-range";

/// Each parameter with its limit, the next double outside it, and the two zeros and a plain value
/// of the wrong sign, all of them outside.
fn limits() -> [(&'static str, f64, [f64; 4]); 3] {
    [
        (
            "raisingSlewRate",
            1e-37,
            [1e-37_f64.next_down(), 0.0, -0.0, -1.0],
        ),
        (
            "fallingSlewRate",
            -1e-37,
            [(-1e-37_f64).next_up(), -0.0, 0.0, 1.0],
        ),
        ("Td", 1e-15, [1e-15_f64.next_down(), 0.0, -0.0, -1.0]),
    ]
}

/// A valid value for each parameter, with `name` replaced by `with`.
fn given(name: &str, with: f64) -> Vec<(&'static str, f64)> {
    [
        ("raisingSlewRate", 1.0),
        ("fallingSlewRate", -1.0),
        ("Td", 1.0),
    ]
    .map(|(each, valid)| (each, if each == name { with } else { valid }))
    .to_vec()
}

/// A one-block document of `path` with `params`.
fn written(path: &str, params: &[Param]) -> String {
    let inputs: &[(&str, &str)] = if path == RAMP {
        &[("u", "Real"), ("active", "Boolean")]
    } else {
        &[("u", "Real")]
    };
    let shape = Shape {
        class: path,
        output: ("y", "Real"),
        inputs,
    };
    document(&shape, params, &[])
}

/// The same with each value as a typed double that reads back to the same bits.
fn file(path: &str, params: &[(&str, f64)]) -> String {
    let params: Vec<Param> = params
        .iter()
        .map(|&(name, number)| value(name, &typed(&format!("{number:e}"), "double")))
        .collect();
    written(path, &params)
}

/// `y` one, two and three seconds after the input steps from 0 to `u`. The step shows from the
/// frame after it on, so the first frame of the three is the one a second later.
fn response(engine: &mut Engine, path: &str, u: f64) -> Values {
    let mut frames = |times: &[f64], u: f64| {
        let mut inputs = vec![("u", Value::Real(u))];
        if path == RAMP {
            inputs.push(("active", Value::Boolean(true)));
        }
        outputs_driven(engine, times, &inputs)
    };
    assert_eq!(frames(&[0.0], 0.0), [Value::Real(0.0)]);
    assert_eq!(frames(&[1.0], u), [Value::Real(0.0)]);
    frames(&[2.0, 3.0, 4.0], u)
}

fn path_of(name: &str) -> String {
    format!("http://example.org#S.blk.{name}")
}

#[test]
fn a_file_with_a_value_outside_its_limit_is_refused() {
    for path in [LIMITER, RAMP] {
        for (name, limit, outside) in limits() {
            loaded(&file(path, &given(name, limit)));
            for number in outside {
                let document = file(path, &given(name, number));
                assert_eq!(
                    refusal_codes(&document),
                    [OUT_OF_RANGE],
                    "{path}: {name} = {number:e}"
                );
            }
            for lexical in ["NaN", "INF", "-INF"] {
                let mut params: Vec<Param> = given(name, 1.0)
                    .into_iter()
                    .filter(|(each, _)| *each != name)
                    .map(|(each, number)| value(each, &typed(&format!("{number:e}"), "double")))
                    .collect();
                params.push(value(name, &typed(lexical, "double")));
                assert_eq!(
                    refusal_codes(&written(path, &params)),
                    ["non-finite-parameter"],
                    "{path}: {name} = {lexical}"
                );
            }
        }
        assert_eq!(
            refusal_codes(&file(path, &[("Td", 1.0)])),
            ["missing-required-parameter"]
        );
    }
}

#[test]
fn the_smallest_accepted_values_run_as_given() {
    for path in [LIMITER, RAMP] {
        // Far from the input the output moves at the rate: one, two and three seconds of it.
        for (name, rate, u) in [
            ("raisingSlewRate", 1e-37, 10.0),
            ("fallingSlewRate", -1e-37, -10.0),
        ] {
            let mut engine = loaded(&file(path, &given(name, rate)));
            assert!(param(&engine, name).bit_eq(&Value::Real(rate)));
            let mut y = 0.0;
            let expected = [(); 3].map(|()| {
                y += rate;
                Value::Real(y)
            });
            assert_eq!(response(&mut engine, path, u), expected, "{path}: {name}");
        }
        // One time constant of 1e-15 s leaves 1/e of a distance that the rate does not limit.
        let params = [("raisingSlewRate", 1e16), ("Td", 1e-15)];
        let mut engine = loaded(&file(path, &params));
        let mut frame = |time: f64, u: f64| {
            let inputs = [("u", Value::Real(u)), ("active", Value::Boolean(true))];
            let inputs = &inputs[..if path == RAMP { 2 } else { 1 }];
            let Value::Real(y) = outputs_driven(&mut engine, &[time], inputs)[0] else {
                panic!("a Real output");
            };
            y
        };
        assert_eq!([frame(0.0, 0.0), frame(1e-15, 1.0)], [0.0, 0.0]);
        let y = frame(2e-15, 1.0);
        assert!((y - 0.632_120_558_828_557_7).abs() < 1e-15, "{path}: {y}");
    }
}

#[test]
fn a_file_that_gives_only_the_raising_rate_loads_unless_its_time_constant_is_outside_the_limit() {
    let smallest = 1e-16_f64;
    for (raising, codes) in [
        (1.0, vec![]),
        (smallest, vec![]),
        // Ten times this is just below 1e-15 s.
        (smallest.next_down(), vec![OUT_OF_RANGE]),
        (1e-37, vec![OUT_OF_RANGE]),
        // The rate itself is outside its limit, which is the one finding.
        (0.0, vec![OUT_OF_RANGE]),
        // Ten times this is infinite.
        (f64::MAX, vec![OUT_OF_RANGE]),
    ] {
        let alone = [("raisingSlewRate", raising)];
        let with_falling = [("raisingSlewRate", raising), ("fallingSlewRate", -2.0)];
        for params in [&alone[..], &with_falling[..]] {
            let document = file(LIMITER, params);
            if codes.is_empty() {
                loaded(&document);
            } else {
                assert_eq!(refusal_codes(&document), codes, "{raising:e}");
            }
        }
        if raising != 0.0 {
            // With a time constant of its own the same rate is inside its limit.
            loaded(&file(LIMITER, &[("raisingSlewRate", raising), ("Td", 1.0)]));
        }
    }
    // The importer reads this name as the largest double.
    let unlimited = value("raisingSlewRate", r#""Modelica.Constants.inf""#);
    assert_eq!(
        refusal_codes(&written(LIMITER, &[unlimited])),
        [OUT_OF_RANGE]
    );
}

#[test]
fn a_parameter_change_outside_the_limit_is_refused_and_leaves_the_value() {
    for path in [LIMITER, RAMP] {
        for (name, limit, outside) in limits() {
            let mut engine = loaded(&file(path, &given(name, limit.signum())));
            engine.halt().expect("halts");
            for number in outside
                .into_iter()
                .chain([f64::NAN, f64::INFINITY, f64::NEG_INFINITY])
            {
                let refused = engine.set_param(&path_of(name), Value::Real(number));
                assert!(
                    matches!(&refused, Err(OcError::ParamRange { path }) if *path == path_of(name)),
                    "{path}: {name} = {number:e}: {refused:?}"
                );
                assert!(param(&engine, name).bit_eq(&Value::Real(limit.signum())));
            }
            engine
                .set_param(&path_of(name), Value::Real(limit))
                .expect("the limit is allowed");
            engine.resume().expect("resumes");
            // The engine runs as one loaded with the limit.
            let u = 10.0 * limit.signum();
            let mut fresh = loaded(&file(path, &given(name, limit)));
            assert_eq!(
                response(&mut engine, path, u),
                response(&mut fresh, path, u),
                "{path}: {name}"
            );
        }
    }
}

#[test]
fn a_changed_rate_is_judged_with_the_time_constant_that_then_holds() {
    let smallest = 1e-16_f64;
    // `Td` left out: it follows the rate.
    let mut follows = loaded(&file(LIMITER, &[("raisingSlewRate", 1.0)]));
    follows.halt().expect("halts");
    let raising = path_of("raisingSlewRate");
    for number in [smallest.next_down(), 1e-37, f64::MAX] {
        assert!(
            matches!(
                follows.set_param(&raising, Value::Real(number)),
                Err(OcError::ParamRange { .. })
            ),
            "{number:e}"
        );
        assert!(param(&follows, "raisingSlewRate").bit_eq(&Value::Real(1.0)));
    }
    follows
        .set_param(&raising, Value::Real(smallest))
        .expect("ten times it is 1e-15 s");
    // A parameter that the model leaves out has no path to change it by.
    for name in ["fallingSlewRate", "Td"] {
        assert!(matches!(
            follows.set_param(&path_of(name), Value::Real(-1.0)),
            Err(OcError::UnknownPoint(_))
        ));
    }
    follows.resume().expect("resumes");

    // `Td` given: the rate has only its own limit.
    let mut given_td = loaded(&file(LIMITER, &[("raisingSlewRate", 1.0), ("Td", 1.0)]));
    given_td.halt().expect("halts");
    for number in [smallest.next_down(), 1e-37, f64::MAX] {
        given_td
            .set_param(&raising, Value::Real(number))
            .expect("inside the limit of the rate");
    }
    given_td.resume().expect("resumes");
}

/// A program of one `LimitSlewRate` with `params`, between a boundary input and output.
fn program(params: &[(&str, f64)]) -> Image {
    let params: Vec<(&str, Value)> = params
        .iter()
        .map(|&(name, number)| (name, Value::Real(number)))
        .collect();
    let mut image = Image::new();
    image.classes = vec![class(LIMITER)];
    image.connectors = 2;
    image.instances = vec![inst(0, LIMITER, &params, &[0], &[1])];
    image.schedule = vec![0];
    image.inputs = vec![input("urn:test:u", crate::blob_image::VType::Real, &[0])];
    image.outputs = vec![out("urn:test:y", 1)];
    image
}

/// The output bits of a decoded program for a step from 0 to `u` after the first frame.
fn program_response(image: &Image, u: f64) -> Vec<u64> {
    let bytes = image.to_bytes();
    let mut decoded = decode(&bytes).expect("the program decodes");
    let mut previous = None;
    [(0.0, 0.0), (1.0, u), (2.0, u), (3.0, u), (4.0, u)]
        .map(|(time, u)| {
            decoded.state.values[0] = Value::Real(u);
            let mut ctx = EvalContext {
                model: &decoded.model,
                schedule: &decoded.schedule,
                blocks: &decoded.blocks,
                diagnostics: &oce_blocks::NoopDiagnostics,
                state: &mut decoded.state,
                initial: previous.is_none(),
                step: oce_graph::frame::frame_step(previous, time),
                skipped: 0.0,
            };
            eval_tick(&mut ctx, time);
            previous = Some(time);
            let Value::Real(y) = decoded.state.values[1] else {
                panic!("a Real output");
            };
            y.to_bits()
        })
        .to_vec()
}

#[test]
fn a_program_is_not_held_to_the_limits_and_its_block_runs_on_them() {
    for (name, limit, outside) in limits() {
        // A falling rate outside its limit takes the raising one with the other sign.
        let runs_on = if name == "fallingSlewRate" {
            -1.0
        } else {
            limit
        };
        for number in outside {
            for u in [10.0, -10.0] {
                assert_eq!(
                    program_response(&program(&given(name, number)), u),
                    program_response(&program(&given(name, runs_on)), u),
                    "{name} = {number:e} toward {u}"
                );
            }
        }
    }
}

#[test]
fn a_program_with_a_value_that_is_not_finite_is_refused() {
    for (parameter, (name, _, _)) in limits().into_iter().enumerate() {
        for number in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                refusal(&program(&given(name, number))),
                BlobError::NonFiniteParameter {
                    block: 0,
                    parameter: parameter as u32
                },
                "{name} = {number}"
            );
        }
    }
}

#[test]
fn a_program_compiled_under_the_earlier_rules_is_refused_by_the_hash_of_its_class() {
    // The hash that `fixtures/blob/class_signatures.tsv` had for the class until issue #1338.
    const EARLIER: u64 = 0xcffc_aeaf_8ced_c059;
    let mut image = program(&given("", 0.0));
    let current = image.classes[0].1;
    image.classes[0].1 = EARLIER;
    assert_eq!(
        refusal(&image),
        BlobError::ClassSignatureMismatch {
            class: 0,
            expected: current,
            found: EARLIER
        }
    );
}
