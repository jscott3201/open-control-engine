//! What each path into the engine does with a `PID` or `PIDWithReset` whose derivative time `Td/Nd`
//! is below the minimum that its source declares (issue #1401).
//!
//! In PD and PID mode `PID.mo` gives `Td/Nd` to the input `T` of a `Derivative`, which declares
//! `min=100*Constants.eps` and divides by the larger of `T` and that limit, `1e-13`. The block of the
//! engine divides by `Td/Nd` as it is. Before, a `Td` of `5e-13` beside the default `Nd` of 10 loaded
//! without a finding, and with `k = 1` and `r = 1` a step of the control error moved the derivative part
//! by 10 times that step, where the source has 5 times.
//!
//! | Path | `Td/Nd` below the limit in PD or PID mode |
//! | --- | --- |
//! | A CXF file | `parameter-out-of-range` |
//! | A model built in code (`src/tests/pid_derivative_time_model_tests.rs`) | the same |
//! | An authored file, `.oce` or JSON (`oce-author`'s `tests/pid_derivative_time.rs`) | the same |
//! | `Engine::set_param`, `Engine::set_params` | the finding of a load, in `OcError::ParamRange` and under `ParamRefusalCause::Range` |
//! | A compiled program | accepted, and runs as before |
//!
//! `oce-validate`'s `params_quotient_tests` has the values around the limit and the pairs in which one
//! of the two is wrong by itself.

use crate::blob_image::{Image, VType};
use crate::blob_models::{class, input, inst, out};
use crate::parameter_documents::{
    Param, Shape, Values, document, load, loaded, outputs_driven, param, shown, typed, value,
};

use oce_api::{DiagCode, Diagnostic, Engine, EnumClassId, OcError, ParamRefusalCause, Value};
use oce_graph::blob::Executable;

const BLOCK: &str = "http://example.org#S.blk";
const CLASSES: [&str; 2] = ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"];
/// The members of `SimpleController` in the order of their ordinals.
const MODES: [&str; 4] = ["P", "PI", "PD", "PID"];
const WITH_DERIVATIVE: [&str; 2] = ["PD", "PID"];

/// `Td` and `Nd` as a model gives them.
type Pair = (Option<f64>, Option<f64>);

/// The last pair on the good side of the limit for each way to it: a small `Td` beside the default
/// `Nd`, a large `Nd` beside the default `Td`, and both given.
const AT_THE_LIMIT: [Pair; 3] = [
    (Some(1e-12), None),
    (None, Some(1e12)),
    (Some(1e-13), Some(1.0)),
];

/// The next double of one of the two beyond each of [`AT_THE_LIMIT`], and pairs far beyond.
fn refused() -> [Pair; 6] {
    [
        (Some(1e-12_f64.next_down()), None),
        (None, Some(1e12_f64.next_up())),
        (Some(1e-13), Some(1.0_f64.next_up())),
        (Some(1e-13), None),
        (None, Some(1e15)),
        (Some(5e-13), Some(1e300)),
    ]
}

fn path_of(name: &str) -> String {
    format!("{BLOCK}.{name}")
}

fn double(name: &str, number: f64) -> Param {
    value(name, &typed(&format!("{number:e}"), "double"))
}

fn mode(member: &str) -> Value {
    let index = MODES.iter().position(|mode| *mode == member);
    Value::Enum {
        class: EnumClassId::SIMPLE_CONTROLLER,
        ordinal: index.expect("a member") as u32 + 1,
    }
}

/// A file with one controller. Its output limits are far enough away to show the derivative part.
fn file(class: &str, member: &str, (td, nd): Pair) -> String {
    let mut inputs = vec![("u_s", "Real"), ("u_m", "Real")];
    if class == "CDL.Reals.PIDWithReset" {
        inputs.push(("trigger", "Boolean"));
    }
    let shape = Shape {
        class,
        output: ("y", "Real"),
        inputs: &inputs,
    };
    let member = format!(r#""Buildings.Controls.OBC.CDL.Types.SimpleController.{member}""#);
    let mut params = vec![
        value("controllerType", &member),
        double("yMin", -1e300),
        double("yMax", 1e300),
    ];
    params.extend(td.map(|td| double("Td", td)));
    params.extend(nd.map(|nd| double("Nd", nd)));
    document(&shape, &params, &[])
}

/// The one finding about the pair.
fn text(class: &str, (td, nd): Pair) -> String {
    let (above, below) = (td.unwrap_or(0.1), nd.unwrap_or(10.0));
    let left_out = match (td, nd) {
        (None, _) => "; `Td` is left out, so it has its default of 0.1",
        (_, None) => "; `Nd` is left out, so it has its default of 10",
        _ => "",
    };
    format!(
        "parameters `Td` and `Nd` on block `{class}` must satisfy Td/Nd >= 1e-13 where \
         `controllerType` is PD or PID; got {}/{} = {}; choose P or PI if no \
         derivative is wanted{left_out}",
        shown(above),
        shown(below),
        shown(above / below)
    )
}

/// The one finding of a load of `document`.
fn finding_of_a_load(document: &str) -> Diagnostic {
    let refused = load(document).err();
    let refused = refused.unwrap_or_else(|| panic!("loads\n{document}"));
    let [finding] = refused.diagnostics() else {
        panic!("one finding: {refused:?}");
    };
    finding.clone()
}

/// The output for a control error of 0, then 0.01 for two frames, a second apart.
fn run(engine: &mut Engine, class: &str) -> Values {
    let mut frames = Vec::new();
    for (time, error) in [(0.0, 0.0), (1.0, 0.01), (2.0, 0.01)] {
        let driven = [
            ("u_s", Value::Real(error)),
            ("u_m", Value::Real(0.0)),
            ("trigger", Value::Boolean(false)),
        ];
        let count = if class == "CDL.Reals.PID" { 2 } else { 3 };
        frames.extend(outputs_driven(engine, &[time], &driven[..count]).0);
    }
    Values(frames)
}

fn stopped(document: &str) -> Engine {
    let mut engine = loaded(document);
    engine.halt().expect("halts");
    engine
}

#[test]
fn a_file_below_the_smallest_derivative_time_is_refused_with_one_finding() {
    for class in CLASSES {
        for member in WITH_DERIVATIVE {
            for pair in refused() {
                let finding = finding_of_a_load(&file(class, member, pair));
                assert_eq!(finding.message, text(class, pair));
                assert_eq!(finding.code, DiagCode::ParameterOutOfRange);
                assert_eq!(finding.severity.as_str(), "error");
                assert_eq!(finding.subject.as_deref(), Some(BLOCK));
                assert_eq!(finding.replaced(), None, "no block runs on another value");
            }
        }
    }
}

#[test]
fn a_file_at_the_smallest_derivative_time_or_without_a_derivative_part_loads_without_a_finding() {
    for class in CLASSES {
        for member in MODES {
            let derivative = WITH_DERIVATIVE.contains(&member);
            let beyond = refused().into_iter().filter(|_| !derivative);
            for pair in AT_THE_LIMIT.into_iter().chain(beyond) {
                let document = file(class, member, pair);
                let (report, _) = Engine::new()
                    .load_cxf(document.as_bytes())
                    .unwrap_or_else(|error| panic!("{class} {member} {pair:?}: {error:?}"));
                assert_eq!(report.warnings, []);
                let engine = loaded(&document);
                for (name, given) in [("Td", pair.0), ("Nd", pair.1)] {
                    if let Some(given) = given {
                        assert!(param(&engine, name).bit_eq(&Value::Real(given)));
                    }
                }
            }
        }
    }
}

/// At the limit the source divides by `Td/Nd` as the block does, so the step of 0.01 gives
/// `k*(1 + Nd)` times itself in PD mode, with an `r` of 1.
#[test]
fn a_controller_at_the_smallest_derivative_time_has_the_gain_of_the_source() {
    for class in CLASSES {
        for (pair, nd) in AT_THE_LIMIT.into_iter().zip([10.0, 1e12, 1.0]) {
            let ran = run(&mut loaded(&file(class, "PD", pair)), class);
            let step = ran[1].as_real().expect("a Real");
            let expected = 0.01 * (1.0 + nd);
            assert!((step / expected - 1.0).abs() < 1e-12, "{pair:?}: {step}");
        }
    }
}

/// The state of `engine` is as it was, no change is pending, and it has no finding.
fn assert_unchanged(engine: &Engine, before: &[u8]) {
    assert_eq!(engine.param_findings(), []);
    let state = engine.state_snapshot().expect("no change is pending");
    assert_eq!(state.as_bytes(), before);
}

/// Each of the three parameters can bring the quotient below its limit, the mode too: a PI controller
/// loads with any two values that pass their own rules, and the change to PID then judges them.
#[test]
fn a_change_of_any_of_the_three_parameters_is_refused_with_the_finding_of_a_load() {
    for class in CLASSES {
        for member in WITH_DERIVATIVE {
            for pair in refused() {
                let expected = [finding_of_a_load(&file(class, member, pair))];
                let sound = |given: Option<f64>, sound| given.map(|_| sound);
                let mut changes = vec![("controllerType", mode(member), "PI", pair)];
                if let Some(td) = pair.0 {
                    let start = (sound(pair.0, 1e299), pair.1);
                    changes.push(("Td", Value::Real(td), member, start));
                }
                if let Some(nd) = pair.1 {
                    let start = (pair.0, sound(pair.1, 0.5));
                    changes.push(("Nd", Value::Real(nd), member, start));
                }
                for (name, change, start_mode, start) in changes {
                    let label = format!("{class} {member} {pair:?}: {name}");
                    let path = path_of(name);
                    let mut engine = stopped(&file(class, start_mode, start));
                    let held = param(&engine, name);
                    let state = engine.state_snapshot().expect("a state").into_bytes();
                    // A list of one change is refused as that change.
                    for in_a_list in [false, true] {
                        let refused = if in_a_list {
                            engine.set_params(&[(&path, change.clone())]).err()
                        } else {
                            engine.set_param(&path, change.clone()).err()
                        };
                        let Some(error @ OcError::ParamRange { .. }) = refused else {
                            panic!("{label}: {refused:?}");
                        };
                        assert_eq!(error.diagnostics(), expected, "{label}");
                        assert!(param(&engine, name).bit_eq(&held), "{label}");
                        assert_unchanged(&engine, &state);
                    }
                    assert_eq!(engine.resume().expect("resumes").warnings, []);
                    let mut fresh = loaded(&file(class, start_mode, start));
                    assert_eq!(run(&mut engine, class), run(&mut fresh, class), "{label}");
                }
            }
        }
    }
}

/// A list is judged by its final values. Two changes that are refused one by one, or in one order
/// only, are made together.
#[test]
fn a_list_is_judged_by_the_quotient_of_its_final_values() {
    let real = Value::Real;
    let [td, nd, kind] = ["Td", "Nd", "controllerType"].map(path_of);
    for class in CLASSES {
        for member in WITH_DERIVATIVE {
            let start = file(class, member, (Some(0.1), Some(10.0)));
            // Each value is wrong beside the one that is held, and the two are at the limit.
            let at_the_limit = (Some(1e-13), Some(1.0));
            let mut engine = stopped(&start);
            assert!(engine.set_param(&td, real(1e-13)).is_err());
            let report = engine.set_params(&[(&td, real(1e-13)), (&nd, real(1.0))]);
            assert_eq!(report.expect("accepted").findings, []);
            assert_eq!(engine.resume().expect("resumes").warnings, []);
            let mut fresh = loaded(&file(class, member, at_the_limit));
            assert_eq!(run(&mut engine, class), run(&mut fresh, class));

            // The two are wrong together and sound one by one.
            let wrong = (Some(1e-11), Some(1e3));
            let expected = [finding_of_a_load(&file(class, member, wrong))];
            let mut engine = stopped(&start);
            let state = engine.state_snapshot().expect("a state").into_bytes();
            let list = [(&*nd, real(1e3)), (&*td, real(1e-11))];
            let refused = engine.set_params(&list);
            let Err(OcError::ParamsRefused { source, .. }) = refused else {
                panic!("{refused:?}");
            };
            let refusals: Vec<_> = source.refusals().collect();
            assert_eq!(refusals.len(), 1, "{refusals:?}");
            assert_eq!(refusals[0].cause, ParamRefusalCause::Range);
            assert_eq!(refusals[0].findings, expected);
            assert_eq!(refusals[0].paths, [&*nd, &*td]);
            assert_unchanged(&engine, &state);

            // A change to a mode with a derivative part is named with the operand that it judges.
            if class == "CDL.Reals.PID" || member == "PID" {
                let wrong = (Some(0.1), Some(1e15));
                let expected = [finding_of_a_load(&file(class, member, wrong))];
                let mut engine = stopped(&file(class, "PI", (Some(0.1), Some(10.0))));
                let state = engine.state_snapshot().expect("a state").into_bytes();
                let list = [(&*kind, mode(member)), (&*nd, real(1e15))];
                let refused = engine.set_params(&list);
                let Err(OcError::ParamsRefused { source, .. }) = refused else {
                    panic!("{refused:?}");
                };
                let refusals: Vec<_> = source.refusals().collect();
                assert_eq!(refusals.len(), 1, "{refusals:?}");
                assert_eq!(refusals[0].cause, ParamRefusalCause::Range);
                assert_eq!(refusals[0].findings, expected);
                assert_eq!(refusals[0].paths, [&*kind, &*nd]);
                assert_unchanged(&engine, &state);
            }

            // The advice of the finding: with P or PI the same two values are accepted. A
            // `PIDWithReset` needs a reload for a change of mode other than between PI and PID.
            for without in ["P", "PI"] {
                let list = [
                    (&*td, real(1e-11)),
                    (&*kind, mode(without)),
                    (&*nd, real(1e3)),
                ];
                let mut engine = stopped(&start);
                let changed = engine.set_params(&list);
                if class == "CDL.Reals.PIDWithReset" && (member, without) != ("PID", "PI") {
                    let Err(OcError::ParamsRefused { source, .. }) = changed else {
                        panic!("{changed:?}");
                    };
                    let causes: Vec<_> = source.refusals().map(|refusal| refusal.cause).collect();
                    assert_eq!(causes, [ParamRefusalCause::Structural]);
                    continue;
                }
                assert_eq!(changed.expect("accepted").findings, []);
                assert_eq!(engine.resume().expect("resumes").warnings, []);
                loaded(&file(class, without, wrong));
            }
        }
    }
}

/// A change that waits for `resume` is judged with the next one, and is still there after a refusal.
#[test]
fn a_refused_change_keeps_the_one_that_is_pending() {
    let [td, nd] = ["Td", "Nd"].map(path_of);
    for class in CLASSES {
        for member in WITH_DERIVATIVE {
            let mut engine = stopped(&file(class, member, (Some(0.1), Some(10.0))));
            engine.set_param(&td, Value::Real(1e-11)).expect("sound");
            let refused = engine
                .set_param(&nd, Value::Real(1e3))
                .expect_err("refused");
            let of_a_load = file(class, member, (Some(1e-11), Some(1e3)));
            assert_eq!(refused.diagnostics(), [finding_of_a_load(&of_a_load)]);
            assert!(param(&engine, "Td").bit_eq(&Value::Real(1e-11)));
            assert!(param(&engine, "Nd").bit_eq(&Value::Real(10.0)));
            engine.set_param(&nd, Value::Real(50.0)).expect("sound");
            assert_eq!(engine.resume().expect("resumes").warnings, []);
            let mut fresh = loaded(&file(class, member, (Some(1e-11), Some(50.0))));
            assert_eq!(run(&mut engine, class), run(&mut fresh, class));
        }
    }
}

/// The output of a program with one `PID` in PD mode for the frames of [`run`].
fn program_run(td: f64, nd: f64) -> Values {
    let params = [
        ("controllerType", mode("PD")),
        ("yMin", Value::Real(-1e300)),
        ("yMax", Value::Real(1e300)),
        ("Td", Value::Real(td)),
        ("Nd", Value::Real(nd)),
    ];
    let path = "CDL.Reals.PID";
    let mut image = Image::new();
    image.classes = vec![class(path)];
    image.connectors = 3;
    image.instances = vec![inst(0, path, &params, &[0, 1], &[2])];
    image.schedule = vec![0];
    image.inputs = vec![
        input("urn:test:u_m", VType::Real, &[1]),
        input("urn:test:u_s", VType::Real, &[0]),
    ];
    image.outputs = vec![out("urn:test:y", 2)];
    let bytes = image.to_bytes();
    let mut program = Executable::from_blob(&bytes).expect("the program decodes");
    let frames = [(0.0, 0.0), (1.0, 0.01), (2.0, 0.01)].map(|(time, error)| {
        let driven = [Value::Real(0.0), Value::Real(error)];
        program
            .execute_frame(time, &driven, &oce_blocks::NoopDiagnostics)
            .expect("the frame runs");
        program.output(0).expect("the output").clone()
    });
    Values(frames.into())
}

/// A compiled program is not held to the limits (the trust model in `docs/compiled-schedule-blob.md`),
/// and this is the case of the issue by numbers. `k` and `r` are 1. The gain of its derivative part
/// is `k*Nd`, so the step of 0.01 gives 0.11 and 1e13. By the equations of the source it is
/// `k*Td/1e-13`, which gives 0.06 and 1e10.
#[test]
fn a_program_is_not_held_to_the_smallest_derivative_time() {
    for (td, nd, of_the_block, of_the_source) in
        [(5e-13, 10.0, 0.11, 0.06), (0.1, 1e15, 1e13, 1e10)]
    {
        let ran = program_run(td, nd);
        let step = ran[1].as_real().expect("a Real");
        assert!((step / of_the_block - 1.0).abs() < 1e-12, "{step}");
        let floored = 0.01 * (1.0 + td / 1e-13);
        assert!((floored / of_the_source - 1.0).abs() < 1e-11, "{floored}");
        assert!(ran[2].bit_eq(&Value::Real(0.01)), "{ran:?}");
    }
}
