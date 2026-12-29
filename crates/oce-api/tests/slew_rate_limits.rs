//! What each path into the engine does with a slew rate or a time constant outside the limits of
//! its source (issue #1338). `LimitSlewRate` and `Ramp` declare the same three limits:
//! `raisingSlewRate` at least `1e-37`, `fallingSlewRate` at most `-1e-37`, `Td` at least `1e-15`.
//!
//! Before, `LimitSlewRate` loaded rates of the wrong sign without a finding. It ran a raising rate
//! of 0 or below as `1e-13` per second, a controller that stands still when it should rise, and a
//! falling rate of 0 or above as minus the raising rate.
//!
//! | Path | Outside its limit | NaN or infinite |
//! | --- | --- | --- |
//! | A CXF file | `parameter-out-of-range` | `non-finite-parameter`, from the resolver |
//! | A model built in code (`src/tests/slew_rate_model_tests.rs`) | `parameter-out-of-range` | `non-finite-parameter`, from the load gate |
//! | An authored file (`oce-author`'s `tests/finding_codes.rs`) | `parameter-out-of-range` | cannot be written |
//! | `Engine::set_param`, `Engine::set_params` | `OcError::ParamRange` | `OcError::ParamRange` |
//! | A compiled program | accepted, and the block runs on the limit | `BlobError::NonFiniteParameter` |
//!
//! A compiled program is not held to the limits (the trust model in `docs/compiled-schedule-blob.md`).
//! One written by a build before these limits can carry a value outside them. A build of the same
//! engine version reads it; any other version refuses it with `BlobError::EngineVersionMismatch`. The
//! programs here are assembled in the test.
//!
//! A `Td` that the model leaves out takes a multiple of `raisingSlewRate`, and that value is held to the
//! limit too. The tests here have it for `LimitSlewRate`, and `source_smallest_values.rs` for `Ramp`.
//!
//! The limits of `LimitSlewRate` are in `oce_blocks::PARAM_LIMITS` and not in its class rules, so
//! no content id, class signature or catalog tag moved with them. The pins of all classes
//! (`blob_goldens.rs`, `content_id_pin.rs`, `catalog_contract.rs`) hold that, and
//! `replay.rs` replays a record written before.

use crate::blob_image::Image;
use crate::blob_models::{class, input, inst, out, refusal};
use crate::expected_error::expected;
use crate::parameter_documents::{
    Param, Shape, Values, document, loaded, outputs_driven, param, refusal_codes, typed, value,
};

use oce_api::{Engine, ExecutionMode, OcError, ParamRefusalCause, Value};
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

/// The engine loaded from `document` in `mode`.
fn loaded_in(mode: ExecutionMode, document: &str) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(document.as_bytes()).expect("loads");
    engine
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

/// In both execution modes: Checked refuses a frame with a value that is not finite.
#[test]
fn the_smallest_accepted_values_run_as_given() {
    for (path, mode) in [
        (LIMITER, ExecutionMode::Reference),
        (LIMITER, ExecutionMode::Checked),
        (RAMP, ExecutionMode::Reference),
        (RAMP, ExecutionMode::Checked),
    ] {
        // Far from the input the output moves at the rate: one, two and three seconds of it.
        for (name, rate, u) in [
            ("raisingSlewRate", 1e-37, 10.0),
            ("fallingSlewRate", -1e-37, -10.0),
        ] {
            let mut engine = loaded_in(mode, &file(path, &given(name, rate)));
            assert!(param(&engine, name).bit_eq(&Value::Real(rate)));
            let mut y = 0.0;
            let expected = [(); 3].map(|()| {
                y += rate;
                Value::Real(y)
            });
            assert_eq!(response(&mut engine, path, u), expected, "{path}: {name}");
        }
        let frames = |params: &[(&str, f64)], at: &[(f64, f64)]| -> Vec<f64> {
            let mut engine = loaded_in(mode, &file(path, params));
            let y = |&(time, u): &(f64, f64)| {
                let inputs = [("u", Value::Real(u)), ("active", Value::Boolean(true))];
                let inputs = &inputs[..if path == RAMP { 2 } else { 1 }];
                match outputs_driven(&mut engine, &[time], inputs)[0] {
                    Value::Real(y) => y,
                    ref other => panic!("{other:?}"),
                }
            };
            at.iter().map(y).collect()
        };
        // One time constant of 1e-15 s leaves 1/e of a distance that the rate does not limit.
        let params = [("raisingSlewRate", 1e16), ("Td", 1e-15)];
        let y = frames(&params, &[(0.0, 0.0), (1e-15, 1.0), (2e-15, 1.0)]);
        assert_eq!(y[..2], [0.0, 0.0]);
        assert!(
            (y[2] - 0.632_120_558_828_557_7).abs() < 1e-15,
            "{path}: {y:?}"
        );
        // All three at their limits, toward the largest inputs and back, over short and long
        // frames.
        let limits = [
            ("raisingSlewRate", 1e-37),
            ("fallingSlewRate", -1e-37),
            ("Td", 1e-15),
        ];
        for u in [1e-300, 1.0, 1e300, f64::MAX] {
            let at = [
                (0.0, 0.0),
                (1e-15, u),
                (1.0, -u),
                (1e9, u),
                (1e300, -u),
                (1.1e300, 0.0),
            ];
            let y = frames(&limits, &at);
            assert!(
                y.iter().all(|y| y.is_finite()),
                "{path} toward {u:e}: {y:?}"
            );
            // The second interval is a second less 1e-15 s.
            let reached = (1e-37 * (1.0 - 1e-15_f64)).min(u);
            assert_eq!(y[..2], [0.0, 0.0], "{path} toward {u:e}");
            assert!(
                (y[2] - reached).abs() <= 1e-14 * reached,
                "{path} toward {u:e}: {y:?}"
            );
        }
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
        (f64::MAX, vec!["non-finite-parameter"]),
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
        ["non-finite-parameter"]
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
                    matches!(&refused, Err(OcError::ParamRange { path, .. }) if *path == path_of(name)),
                    "{path}: {name} = {number:e}: {refused:?}"
                );
                assert!(param(&engine, name).bit_eq(&Value::Real(limit.signum())));
                let findings = refused.expect_err("refused").diagnostics().to_vec();
                assert_eq!(
                    findings.len(),
                    1,
                    "{path}: {name} = {number:e}: {findings:?}"
                );
                // In a list with a sound change of another parameter, only this one is named.
                let other = if name == "Td" {
                    "raisingSlewRate"
                } else {
                    "Td"
                };
                let list = [
                    (&*path_of(other), Value::Real(2.0)),
                    (&*path_of(name), Value::Real(number)),
                ];
                let Err(OcError::ParamsRefused { source, .. }) = engine.set_params(&list) else {
                    panic!("{path}: {name} = {number:e}");
                };
                let refusals: Vec<_> = source.refusals().collect();
                assert_eq!(refusals.len(), 1);
                assert_eq!(refusals[0].cause, ParamRefusalCause::Range);
                assert_eq!(refusals[0].paths, [path_of(name)]);
                assert_eq!(refusals[0].findings, findings);
                assert!(param(&engine, other).bit_eq(&Value::Real(1.0)));
            }
            let report = engine
                .set_params(&[(&*path_of(name), Value::Real(limit))])
                .expect("the limit is allowed in a list");
            assert!(report.findings.is_empty());
            engine
                .set_param(&path_of(name), Value::Real(limit))
                .expect("the limit is allowed");
            let _ = engine.resume().expect("resumes");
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
            Err(OcError::UnknownPoint { .. })
        ));
    }
    let _ = follows.resume().expect("resumes");

    // `Td` given: the rate has only its own limit.
    let mut given_td = loaded(&file(LIMITER, &[("raisingSlewRate", 1.0), ("Td", 1.0)]));
    given_td.halt().expect("halts");
    for number in [smallest.next_down(), 1e-37, f64::MAX] {
        given_td
            .set_param(&raising, Value::Real(number))
            .expect("inside the limit of the rate");
    }
    let _ = given_td.resume().expect("resumes");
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
                expected!(BlobError::NonFiniteParameter {
                    block: 0,
                    parameter: parameter as u32
                }),
                "{name} = {number}"
            );
        }
    }
}

/// A list that changes the rate and the falling rate, with `Td` left out: the time constant that is
/// worked out from the new rate is outside its limit, and the refusal names the rate alone.
#[test]
fn a_refused_worked_out_time_constant_names_the_change_of_the_rate() {
    let given = [("raisingSlewRate", 1.0), ("fallingSlewRate", -1.0)];
    let mut engine = loaded(&file(LIMITER, &given));
    engine.halt().expect("halts");
    for (rate, code) in [(1e-20, OUT_OF_RANGE), (f64::MAX, "non-finite-parameter")] {
        let refused = engine.set_params(&[
            (&path_of("fallingSlewRate"), Value::Real(-2.0)),
            (&path_of("raisingSlewRate"), Value::Real(rate)),
        ]);
        let Err(OcError::ParamsRefused { source, .. }) = refused else {
            panic!("{refused:?}");
        };
        let refusals: Vec<_> = source.refusals().collect();
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].paths, [path_of("raisingSlewRate")]);
        assert_eq!(refusals[0].findings.len(), 1);
        assert_eq!(refusals[0].findings[0].code.as_str(), code);
    }
}

/// What a host shows beside a parameter is what the engine enforces.
#[test]
fn the_declared_bounds_of_each_parameter_are_the_limits() {
    for path in [LIMITER, RAMP] {
        let engine = loaded(&file(path, &given("", 0.0)));
        for (name, limit, _) in limits() {
            let rows = engine.params().to_vec();
            let row = rows.iter().find(|(path, ..)| *path == path_of(name));
            let declared = &row.expect("a parameter").2;
            let expected = if limit > 0.0 {
                (Some(limit), None)
            } else {
                (None, Some(limit))
            };
            assert_eq!((declared.min, declared.max), expected, "{path}: {name}");
        }
    }
}
