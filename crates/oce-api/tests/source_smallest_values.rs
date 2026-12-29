//! What each path into the engine does with a value below the minimum that the source of
//! `MovingAverage`, `Ramp` or `SampleTrigger` declares, and with an `h` of `Stage` just outside its two
//! limits (issue #1346).
//!
//! `MovingAverage.mo` declares `delta` with `min=1E-5`, `Ramp.mo` declares `Td` with
//! `min=Constants.eps` and works it out as `raisingSlewRate*0.001` where it is left out, and
//! `SampleTrigger.mo` declares `period` with `final min=Constants.small`. Before, a `delta` of `1e-6`
//! loaded without a finding and ran as `1e-5`; a rate of `1e-13` gave a `Td` of `1e-16` that the same
//! class refuses when it is written; a `period` of `1e-38` loaded.
//!
//! | Path | Below the limit | NaN or infinite |
//! | --- | --- | --- |
//! | A CXF file | `parameter-out-of-range` | `non-finite-parameter`, from the resolver |
//! | A model built in code (`src/tests/source_smallest_value_model_tests.rs`) | the same | `non-finite-parameter`, from the load gate |
//! | An authored file, `.oce` or JSON (`oce-author`'s `tests/source_smallest_values.rs`) | the same | cannot be written |
//! | `Engine::set_param`, `Engine::set_params` | the finding of a load, in `OcError::ParamRange` and under `ParamRefusalCause::Range` | the same two, with `non-finite-parameter` |
//! | A compiled program | accepted | `BlobError::NonFiniteParameter` |
//!
//! A compiled program is not held to the limits (the trust model in `docs/compiled-schedule-blob.md`).
//! One written by a build before these limits can carry such a value, and its block runs as it did
//! there: a `MovingAverage` on `1e-5`, a `Ramp` on a `Td` of `1e-15`, a `SampleTrigger` on the period
//! that it has. A build of the same engine version reads it; any other version refuses it with
//! `BlobError::EngineVersionMismatch`. The programs here are assembled in the test.
//!
//! **A period at the limit is still finer than most clocks.** The limit is the minimum that
//! the source declares, and no more. A frame a second after the start is refused for a period of `1e-37` too, since the
//! number of periods since the start does not fit the clock of the block.
//!
//! The limits are in `oce_blocks::PARAM_LIMITS` and not in the class rules, so no content id, class
//! signature or catalog tag moved with them. The pins of all classes (`blob_goldens.rs`,
//! `content_id_pin.rs`, `catalog_contract.rs`) hold that.

use crate::blob_image::{Image, VType};
use crate::blob_models::{class, input, inst, out, refusal};
use crate::expected_error::expected;
use crate::parameter_documents::{
    Param, Shape, Values, document, load, loaded, outputs_driven, param, refusal_codes, typed,
    value,
};

use oce_api::{DiagCode, Diagnostic, Engine, OcError, ParamRefusalCause, Value};
use oce_graph::blob::{BlobError, Executable};
use oce_graph::frame::FrameRefusal;

const BLOCK: &str = "http://example.org#S.blk";
const AVERAGE: &str = "CDL.Reals.MovingAverage";
const RAMP: &str = "CDL.Reals.Ramp";
const TRIGGER: &str = "CDL.Logical.Sources.SampleTrigger";
const STAGE: &str = "CDL.Integers.Stage";
const NOT_FINITE: [f64; 3] = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

/// One of the three classes with the parameter that a model gives.
#[derive(Clone, Copy, Debug)]
struct Source {
    class: &'static str,
    name: &'static str,
    /// The smallest value that the class accepts for `name`.
    smallest: f64,
    /// The next parameter of the class, with a value that it accepts and a finite one that it
    /// refuses, if there is one.
    beside: Option<(&'static str, f64, Option<f64>)>,
}

/// A thousandth of `1e-12` is the double `1e-15`, and that of the next double below is not.
const SOURCES: [Source; 3] = [
    Source {
        class: AVERAGE,
        name: "delta",
        smallest: 1e-5,
        beside: None,
    },
    Source {
        class: RAMP,
        name: "raisingSlewRate",
        smallest: 1e-12,
        beside: Some(("fallingSlewRate", -2.0, Some(3.0))),
    },
    Source {
        class: TRIGGER,
        name: "period",
        smallest: 1e-37,
        beside: Some(("shift", 0.25, None)),
    },
];

fn path_of(name: &str) -> String {
    format!("{BLOCK}.{name}")
}

fn double(name: &str, number: f64) -> Param {
    value(name, &typed(&format!("{number:e}"), "double"))
}

impl Source {
    /// A file with one block of the class and `params`.
    fn written(self, params: &[Param]) -> String {
        let (output, inputs): (_, &[(&str, &str)]) = match self.class {
            AVERAGE => (("y", "Real"), &[("u", "Real")]),
            RAMP => (("y", "Real"), &[("u", "Real"), ("active", "Boolean")]),
            _ => (("y", "Boolean"), &[]),
        };
        let shape = Shape {
            class: self.class,
            output,
            inputs,
        };
        document(&shape, params, &[])
    }

    /// A file that gives `name` as `number`, read back to the same bits, and a sound value of the
    /// next parameter.
    fn file(self, number: f64) -> String {
        let beside = self.beside.map(|(name, _, _)| match name {
            "fallingSlewRate" => double(name, -1.0),
            _ => double(name, 0.0),
        });
        let given = [double(self.name, number)];
        self.written(&given.into_iter().chain(beside).collect::<Vec<_>>())
    }

    /// Values below the smallest accepted one, the closest first.
    fn refused(self) -> [f64; 7] {
        let below = self.smallest.next_down();
        let tenth = self.smallest / 10.0;
        [below, tenth, 5e-324, 0.0, -0.0, -1.0, f64::MIN]
    }

    /// The text of the one finding about `number`. The class rules have the first word where a value
    /// is not above 0.
    fn text(self, number: f64) -> String {
        let Source { class, name, .. } = self;
        let on = format!("on block `{class}` must be");
        match class {
            AVERAGE if number <= 0.0 => format!("parameter `{name}` {on} > 0; got {number}"),
            TRIGGER if number <= 0.0 => {
                format!("parameter `{name}` {on} finite and > 0; got {number}")
            }
            AVERAGE => format!("parameter `{name}` {on} >= 0.00001; got {number}"),
            TRIGGER => format!("parameter `{name}` {on} >= {}; got {number}", self.smallest),
            _ if number < 1e-37 => {
                format!("parameter `{name}` {on} >= {}; got {number}", 1e-37)
            }
            _ => format!(
                "parameter `Td` {on} >= 0.000000000000001; got {}; `Td` is left out, so it is \
                 `raisingSlewRate * 0.001` with `raisingSlewRate` = {number}",
                number * 0.001
            ),
        }
    }

    /// The outputs of `engine` over frames that are as long as the smallest value of the class.
    fn run(self, engine: &mut Engine) -> Values {
        let step = if self.class == RAMP {
            1e-15
        } else {
            self.smallest
        };
        let mut frames = Vec::new();
        for count in 0..6_u32 {
            let u = Value::Real(f64::from(count * count));
            let driven = [("u", u), ("active", Value::Boolean(true))];
            let driven = match self.class {
                AVERAGE => &driven[..1],
                RAMP => &driven[..],
                _ => &[],
            };
            let time = f64::from(count) * step * 0.5;
            frames.extend(outputs_driven(engine, &[time], driven).0);
        }
        Values(frames)
    }

    /// A stopped engine that was loaded with `number`.
    fn stopped(self, number: f64) -> Engine {
        let mut engine = loaded(&self.file(number));
        engine.halt().expect("halts");
        engine
    }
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

#[test]
fn a_file_below_the_smallest_value_is_refused_with_one_finding() {
    for source in SOURCES {
        for number in source.refused() {
            let finding = finding_of_a_load(&source.file(number));
            assert_eq!(finding.message, source.text(number));
            assert_eq!(finding.code, DiagCode::ParameterOutOfRange);
            assert_eq!(finding.severity.as_str(), "error");
            assert_eq!(finding.subject.as_deref(), Some(BLOCK));
            assert_eq!(finding.replaced(), None, "no block runs on another value");
        }
        for lexical in ["NaN", "INF", "-INF"] {
            let document = source.written(&[value(source.name, &typed(lexical, "double"))]);
            assert_eq!(refusal_codes(&document), ["non-finite-parameter"]);
        }
        // An Integer in the file is its Real value.
        let integer = |number| source.written(&[value(source.name, number)]);
        assert_eq!(refusal_codes(&integer("0")), ["parameter-out-of-range"]);
        assert!(load(&integer("1")).is_ok());
    }
}

#[test]
fn the_smallest_value_loads_without_a_finding_and_keeps_its_bits() {
    for source in SOURCES {
        for number in [source.smallest, source.smallest.next_up(), 1.0] {
            let document = source.file(number);
            let (report, _) = Engine::new()
                .load_cxf(document.as_bytes())
                .unwrap_or_else(|error| panic!("{source:?}: {number:e}: {error:?}"));
            assert_eq!(report.warnings, []);
            let engine = loaded(&document);
            assert!(param(&engine, source.name).bit_eq(&Value::Real(number)));
        }
    }
}

/// `Ramp` with a `Td` of its own: the rate has only its own limit. What is worked out from a rate is
/// judged as the same `Td` in the file.
#[test]
fn a_time_constant_of_a_ramp_is_judged_the_same_given_or_left_out() {
    let ramp = SOURCES[1];
    let given = |rate, td| ramp.written(&[double("raisingSlewRate", rate), double("Td", td)]);
    for rate in [
        1e-12_f64,
        1e-12_f64.next_down(),
        1e-13,
        1e-37,
        1.0,
        f64::MAX,
    ] {
        let left_out = load(&ramp.file(rate)).is_ok();
        assert_eq!(
            left_out,
            load(&given(1.0, rate * 0.001)).is_ok(),
            "{rate:e}"
        );
        assert_eq!(left_out, rate >= 1e-12, "{rate:e}");
        loaded(&given(rate, 1.0));
    }
}

/// Every frame falls inside or at the end of the smallest window, time constant or period.
#[test]
fn the_smallest_value_runs_as_given() {
    let [average, ramp, trigger] = SOURCES;
    let run = |source: Source, number| source.run(&mut loaded(&source.file(number)));
    // Half a period on each side of a start: on for the whole of one frame at each start.
    let on = [true, false, true, false, true, false].map(Value::Boolean);
    assert_eq!(run(trigger, trigger.smallest), on);
    assert_ne!(run(trigger, 2.0 * trigger.smallest), on);
    // The two others are told from twice their value.
    for source in [average, ramp] {
        let ran = run(source, source.smallest);
        assert!(ran.iter().all(|y| y.as_real().unwrap().is_finite()));
        assert_ne!(ran, run(source, 2.0 * source.smallest), "{source:?}");
    }
}

/// What the module says about a period that is finer than the clock.
#[test]
fn a_frame_a_second_later_is_refused_for_the_smallest_period_too() {
    let mut engine = loaded(&SOURCES[2].file(1e-37));
    let first = engine.prepare_frame(0.0, &[]).expect("prepares");
    engine.execute_frame(first).expect("executes");
    let later = engine.prepare_frame(1.0, &[]);
    let Err(refused) = later.and_then(|frame| engine.execute_frame(frame).map(|_| ())) else {
        panic!("the frame runs");
    };
    let text = "model time cannot be represented by loaded block state: t_now=1";
    assert_eq!(refused.to_string(), text);
    // The clock of a second reaches this period and holds it.
    let mut engine = loaded(&SOURCES[2].file(1e-3));
    let ran = outputs_driven(&mut engine, &[0.0, 1.0], &[]);
    assert_eq!(ran, [Value::Boolean(true), Value::Boolean(true)]);
}

/// The value, the findings and the state of `engine` are as before the refused change, and none is
/// pending.
fn assert_unchanged(source: Source, engine: &Engine, before: &[u8], held: f64) {
    assert!(param(engine, source.name).bit_eq(&Value::Real(held)));
    assert_eq!(engine.param_findings(), []);
    let state = engine.state_snapshot().expect("no change is pending");
    assert_eq!(state.as_bytes(), before);
}

#[test]
fn a_change_below_the_smallest_value_is_refused_with_the_finding_of_a_load() {
    for source in SOURCES {
        let path = path_of(source.name);
        let mut engine = source.stopped(1.0);
        let state = engine.state_snapshot().expect("a state").into_bytes();
        for number in source.refused() {
            let refused = engine.set_param(&path, Value::Real(number));
            let Err(error @ OcError::ParamRange { .. }) = refused else {
                panic!("{source:?}: {number:e}: {refused:?}");
            };
            let of_a_load = [finding_of_a_load(&source.file(number))];
            assert_eq!(error.diagnostics(), of_a_load);
            assert_unchanged(source, &engine, &state, 1.0);
        }
        for number in NOT_FINITE {
            let refused = engine.set_param(&path, Value::Real(number));
            let Err(error @ OcError::ParamRange { .. }) = refused else {
                panic!("{source:?}: {number}: {refused:?}");
            };
            let codes: Vec<_> = error.diagnostics().iter().map(|d| d.code).collect();
            assert_eq!(codes, [DiagCode::NonFiniteParameter], "{number}");
            assert_unchanged(source, &engine, &state, 1.0);
        }
        assert_eq!(engine.resume().expect("resumes").findings, []);
        assert_eq!(
            source.run(&mut engine),
            source.run(&mut loaded(&source.file(1.0)))
        );
    }
}

/// A change that waits for `resume` is still there after a refused one.
#[test]
fn a_refused_change_keeps_the_one_that_is_pending() {
    for source in SOURCES {
        let path = path_of(source.name);
        let mut engine = source.stopped(1.0);
        let pending = 2.0 * source.smallest;
        engine
            .set_param(&path, Value::Real(pending))
            .expect("sound");
        for number in source.refused() {
            let one = engine.set_param(&path, Value::Real(number));
            assert!(matches!(one, Err(OcError::ParamRange { .. })), "{one:?}");
            // A list of one change is refused as that change.
            let list = engine.set_params(&[(&path, Value::Real(number))]);
            assert!(matches!(list, Err(OcError::ParamRange { .. })), "{list:?}");
            assert!(param(&engine, source.name).bit_eq(&Value::Real(pending)));
        }
        assert_eq!(engine.resume().expect("resumes").findings, []);
        let mut fresh = loaded(&source.file(pending));
        assert_eq!(source.run(&mut engine), source.run(&mut fresh));
    }
}

/// A list is refused whole. One bad change beside a good one is named alone; two bad ones are both
/// named, in the order of the list. The findings have the same order whichever way round it is.
#[test]
fn a_list_with_such_a_change_is_refused_whole_and_names_what_is_wrong() {
    for source in SOURCES {
        let path = path_of(source.name);
        let mut engine = source.stopped(1.0);
        let state = engine.state_snapshot().expect("a state").into_bytes();
        for number in source.refused() {
            let of_a_load = [finding_of_a_load(&source.file(number))];
            let bad = (&*path, Value::Real(number));
            let Some((beside, good, wrong)) = source.beside else {
                // The class has no other parameter, and a list of one is refused as that change.
                let Err(error @ OcError::ParamRange { .. }) = engine.set_params(&[bad]) else {
                    panic!("{source:?}: {number:e}");
                };
                assert_eq!(error.diagnostics(), of_a_load);
                assert_unchanged(source, &engine, &state, 1.0);
                continue;
            };
            let beside = path_of(beside);
            let lists = [(good, 1)].into_iter().chain(wrong.map(|wrong| (wrong, 2)));
            for (other, count) in lists {
                let mut list = [(&*beside, Value::Real(other)), bad.clone()];
                let mut seen = Vec::new();
                for _ in 0..2 {
                    list.reverse();
                    let refused = engine.set_params(&list);
                    let Err(OcError::ParamsRefused { source: error, .. }) = refused else {
                        panic!("{source:?}: {number:e}, {other}: {refused:?}");
                    };
                    let refusals: Vec<_> = error
                        .refusals()
                        .map(|each| (each.paths.to_vec(), each.cause, each.findings.to_vec()))
                        .collect();
                    let findings: usize = refusals.iter().map(|each| each.2.len()).sum();
                    assert_eq!(findings, count, "{refusals:?}");
                    let ours = refusals.iter().find(|each| each.0.contains(&path));
                    let ours = ours.expect("the change is named");
                    assert_eq!(ours.1, ParamRefusalCause::Range);
                    assert!(ours.2.contains(&of_a_load[0]), "{ours:?}");
                    let named = refusals.iter().any(|each| each.0.contains(&beside));
                    assert_eq!(named, count == 2, "{refusals:?}");
                    assert_unchanged(source, &engine, &state, 1.0);
                    if let [both] = &refusals[..]
                        && count == 2
                    {
                        assert!(both.0.iter().eq(list.iter().map(|(path, _)| path)));
                    }
                    seen.push(refusals.into_iter().map(|each| each.2).collect::<Vec<_>>());
                }
                assert_eq!(seen[0], seen[1]);
            }
        }
    }
}

#[test]
fn a_change_to_the_smallest_value_runs_as_a_file_with_it() {
    for source in SOURCES {
        let path = path_of(source.name);
        let change = Value::Real(source.smallest);
        for in_a_list in [false, true] {
            let mut engine = source.stopped(1.0);
            if in_a_list {
                let report = engine.set_params(&[(&path, change.clone())]);
                assert_eq!(report.expect("accepted").findings, []);
            } else {
                engine.set_param(&path, change.clone()).expect("accepted");
            }
            assert_eq!(engine.resume().expect("resumes").findings, []);
            let mut fresh = loaded(&source.file(source.smallest));
            assert_eq!(source.run(&mut engine), source.run(&mut fresh));
        }
    }
}

/// What a host shows beside each parameter is what the engine enforces.
#[test]
fn the_declared_bounds_are_the_limits() {
    for (source, least) in SOURCES.into_iter().zip([1e-5, 1e-37, 1e-37]) {
        let rows = loaded(&source.file(1.0)).params().to_vec();
        let path = path_of(source.name);
        let row = rows.iter().find(|(each, ..)| *each == path).expect("a row");
        let bits = row.2.min.map(f64::to_bits);
        assert_eq!((bits, row.2.max), (Some(f64::to_bits(least)), None));
    }
}

/// A file with one `Stage` of `n` and `h`.
fn stage(n: i64, h: f64) -> String {
    stage_holding(n, 0.0, h)
}

/// The same with a hold of `hold` seconds.
fn stage_holding(n: i64, hold: f64, h: f64) -> String {
    let shape = Shape {
        class: STAGE,
        output: ("y", "Integer"),
        inputs: &[("u", "Real")],
    };
    let params = [
        value("n", &n.to_string()),
        double("holdDuration", hold),
        double("h", h),
    ];
    document(&shape, &params, &[])
}

/// The load and both ways of a change judge `h` by the limits as the source writes them. The two
/// values that are refused here loaded before, since their products with `n` round to the limits.
#[test]
fn a_hysteresis_of_a_stage_is_judged_by_the_divided_limits_on_every_path() {
    for (n, limit, outside, text) in [
        (
            5,
            0.001 / 5.0_f64,
            (0.001 / 5.0_f64).next_down(),
            "0.0002 <= h <= 0.1; got 0.00019999999999999998",
        ),
        (
            3,
            0.5 / 3.0_f64,
            (0.5 / 3.0_f64).next_up(),
            "0.0003333333333333333 <= h <= 0.16666666666666666; got 0.16666666666666669",
        ),
    ] {
        let finding = finding_of_a_load(&stage(n, outside));
        assert_eq!(
            finding.message,
            format!(
                "parameter `h` on block `{STAGE}` must satisfy 0.001/n <= h <= 0.5/n, which is {text}"
            )
        );
        let path = path_of("h");
        let mut engine = loaded(&stage(n, limit));
        engine.halt().expect("halts");
        let refused = engine.set_param(&path, Value::Real(outside));
        assert_eq!(
            refused.expect_err("refused").diagnostics(),
            std::slice::from_ref(&finding)
        );
        // A list with a sound change beside it.
        let hold = path_of("holdDuration");
        let list = [(&*hold, Value::Real(1.0)), (&*path, Value::Real(outside))];
        let refused = engine.set_params(&list);
        let Err(OcError::ParamsRefused { source, .. }) = refused else {
            panic!("{refused:?}");
        };
        let refusals: Vec<_> = source.refusals().collect();
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].paths, [&*path]);
        assert_eq!(refusals[0].findings, [finding]);
        assert!(param(&engine, "h").bit_eq(&Value::Real(limit)));
        engine.set_param(&path, Value::Real(limit)).expect("sound");
    }
}

/// The product of this limit and `n` rounds to below 0.001, so a load and a change refused it before.
#[test]
fn the_lower_limit_of_a_stage_is_accepted_where_its_product_is_too_small() {
    for n in [16_767_i64, 2_132_209] {
        let least = 0.001 / n as f64;
        assert!(least * (n as f64) < 0.001);
        assert!(param(&loaded(&stage(n, least)), "h").bit_eq(&Value::Real(least)));
        let mut engine = loaded(&stage(1, 0.25));
        engine.halt().expect("halts");
        let (count, h) = (path_of("n"), path_of("h"));
        let list = [(&*count, Value::Integer(n)), (&*h, Value::Real(least))];
        let report = engine.set_params(&list).expect("accepted");
        assert_eq!(report.findings.len(), 1, "the warning about a hold of 0");
        assert!(param(&engine, "h").bit_eq(&Value::Real(least)));
    }
}

/// A wrong `holdDuration` says nothing about `h`, so both have a finding. A wrong `n` divides the limits
/// of `h`, so `h` waits and is not named.
#[test]
fn a_hysteresis_of_a_stage_waits_for_the_number_of_stages_alone() {
    let about_h = format!(
        "parameter `h` on block `{STAGE}` must satisfy 0.001/n <= h <= 0.5/n, which is \
         0.001 <= h <= 0.5; got 5"
    );
    let about_hold = format!("parameter `holdDuration` on block `{STAGE}` must be >= 0; got -1");
    let about_n = format!("parameter `n` on block `{STAGE}` must be >= 1; got 0");
    for (n, hold, h, expected, named) in [
        (
            1,
            -1.0,
            5.0,
            vec![about_h, about_hold],
            vec!["n", "holdDuration", "h"],
        ),
        (0, 1.0, 0.25, vec![about_n], vec!["n"]),
    ] {
        let refused = load(&stage_holding(n, hold, h)).err().expect("refused");
        let texts = |found: &[Diagnostic]| -> Vec<String> {
            found.iter().map(|each| each.message.clone()).collect()
        };
        assert_eq!(texts(refused.diagnostics()), expected);
        let mut engine = loaded(&stage_holding(1, 1.0, 0.5));
        engine.halt().expect("halts");
        let paths = ["n", "holdDuration", "h"].map(path_of);
        let values = [Value::Integer(n), Value::Real(hold), Value::Real(h)];
        let list: Vec<_> = paths.iter().map(|path| &**path).zip(values).collect();
        let refused = engine.set_params(&list);
        let Err(OcError::ParamsRefused { source, .. }) = refused else {
            panic!("{refused:?}");
        };
        let refusals: Vec<_> = source.refusals().collect();
        assert_eq!(refusals.len(), 1);
        assert_eq!(texts(refusals[0].findings), expected);
        assert!(
            refusals[0]
                .paths
                .iter()
                .eq(named.into_iter().map(path_of).collect::<Vec<_>>().iter())
        );
    }
}

/// A program of one block of `path` with `params`, its inputs on the boundary.
fn program(path: &str, params: &[(&str, Value)]) -> Image {
    // In the order of their names; the ports of `Ramp` are `u` and then `active`.
    let mut inputs = vec![input("urn:test:u", VType::Real, &[0])];
    if path == RAMP {
        inputs.insert(0, input("urn:test:active", VType::Boolean, &[1]));
    } else if path == TRIGGER {
        inputs.clear();
    }
    let count = inputs.len() as u32;
    let targets: Vec<u32> = (0..count).collect();
    let mut image = Image::new();
    image.classes = vec![class(path)];
    image.connectors = count + 1;
    image.instances = vec![inst(0, path, params, &targets, &[count])];
    image.schedule = vec![0];
    image.inputs = inputs;
    image.outputs = vec![out("urn:test:y", count)];
    image
}

/// The output of `image` for each time and `u`, or the first refusal of a frame.
fn program_run(image: &Image, frames: &[(f64, f64)]) -> Result<Values, FrameRefusal> {
    let bytes = image.to_bytes();
    let mut program = Executable::from_blob(&bytes).expect("the program decodes");
    let mut ran = Vec::new();
    for &(time, u) in frames {
        let driven = [Value::Boolean(true), Value::Real(u)];
        let driven = &driven[2 - program.inputs().len()..];
        program.execute_frame(time, driven, &oce_blocks::NoopDiagnostics)?;
        ran.push(program.output(0).expect("the output").clone());
    }
    Ok(Values(ran))
}

#[test]
fn a_program_is_not_held_to_the_smallest_values() {
    let real = |name, number| (name, Value::Real(number));
    // A window below 1e-5 s runs as 1e-5 s.
    let micro: Vec<_> = [
        (0., 1.),
        (2., 3.),
        (4., 5.),
        (20., 7.),
        (40., 9.),
        (43., 11.),
    ]
    .map(|(time, u)| (time * 1e-6, u))
    .into();
    let average = |delta| program_run(&program(AVERAGE, &[real("delta", delta)]), &micro).unwrap();
    for delta in [1e-6, 1e-5_f64.next_down()] {
        assert_eq!(average(delta), average(1e-5), "{delta:e}");
    }
    assert_ne!(average(2e-5), average(1e-5));
    // A time constant that is worked out below 1e-15 s runs as 1e-15 s, as one that is given.
    let rate = 1e-13;
    let frames: Vec<_> = (0..6_u32)
        .map(|count| (f64::from(count) * 5e-16, f64::from(count) * 1e-29))
        .collect();
    let ramp = |params: &[(&str, Value)]| program_run(&program(RAMP, params), &frames).unwrap();
    let left_out = ramp(&[real("raisingSlewRate", rate)]);
    for td in [1e-15, 1e-16] {
        let given = ramp(&[real("raisingSlewRate", rate), real("Td", td)]);
        assert_eq!(left_out, given, "{td:e}");
    }
    let longer = ramp(&[real("raisingSlewRate", rate), real("Td", 2e-15)]);
    assert_ne!(left_out, longer);
    // A period below 1e-37 s is the period of the block, as far as the clock follows it.
    let trigger = program(TRIGGER, &[real("period", 1e-38)]);
    let on = [true, false, true].map(Value::Boolean);
    let frames = [(0.0, 0.0), (5e-39, 0.0), (1e-38, 0.0)];
    assert_eq!(program_run(&trigger, &frames).unwrap(), on);
    let later = program_run(&trigger, &[(0.0, 0.0), (1.0, 0.0)]).expect_err("too fine");
    assert_eq!(
        later.to_string(),
        "model time cannot be represented by block state: t_now=1"
    );
    // A hysteresis just outside its limits is the hysteresis of the block.
    for (n, h) in [
        (5, (0.001 / 5.0_f64).next_down()),
        (3, (0.5 / 3.0_f64).next_up()),
    ] {
        let params = [
            ("n", Value::Integer(n)),
            real("holdDuration", 0.0),
            real("h", h),
        ];
        let ran = program_run(&program(STAGE, &params), &[(0.0, 0.0), (1.0, 1.0)]).unwrap();
        assert_eq!(ran, [Value::Integer(0), Value::Integer(n)]);
    }
    for (path, name) in [
        (AVERAGE, "delta"),
        (RAMP, "raisingSlewRate"),
        (TRIGGER, "period"),
    ] {
        for number in NOT_FINITE {
            assert_eq!(
                refusal(&program(path, &[real(name, number)])),
                expected!(BlobError::NonFiniteParameter {
                    block: 0,
                    parameter: 0
                })
            );
        }
    }
}
