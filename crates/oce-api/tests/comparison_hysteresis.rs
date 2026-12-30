//! What each path into the engine does with a negative hysteresis `h` of the four comparison blocks
//! (issue #1344).
//!
//! `Greater.mo`, `GreaterThreshold.mo`, `Less.mo` and `LessThreshold.mo` declare `h` with
//! `final min=0`, and a load refuses what that declaration excludes. (Their assertion of `h >= 0`
//! is in the inner block that exists only at `h >= 1E-10`, so it never sees a negative `h`.)
//! Before, the engine loaded a negative value without a finding and ran the block as if `h` were
//! 0, so its output switched at every crossing.
//!
//! | Path | `h` below 0 | NaN or infinite |
//! | --- | --- | --- |
//! | A CXF file | `parameter-out-of-range` | `non-finite-parameter`, from the resolver |
//! | A model built in code (`src/tests/comparison_hysteresis_model_tests.rs`) | the same | `non-finite-parameter`, from the load gate |
//! | An authored file, `.oce` or JSON (`oce-author`'s `tests/comparison_hysteresis.rs`) | the same | cannot be written |
//! | `Engine::set_param`, `Engine::set_params` | the finding of a load, in `OcError::ParamRange` and under `ParamRefusalCause::Range` | the same two, with `non-finite-parameter` |
//! | A compiled program | accepted, and the block runs as with 0 | `BlobError::NonFiniteParameter` |
//!
//! A compiled program is not held to the limits (the trust model in `docs/compiled-schedule-blob.md`).
//! One written by a build before this limit can carry a negative `h`, and its block runs without
//! memory, as it did there. A build of the same engine version reads it; any other version refuses it
//! with `BlobError::EngineVersionMismatch`. The programs here are assembled in the test.
//!
//! **`-0.0` is allowed.** The source declares a minimum of 0, and `-0.0 >= 0` is true. The block
//! runs as with 0, and the value keeps its sign bit where it is read back.
//!
//! Whether a block with a small `h` remembers its output is in `comparison_memory.rs`.
//!
//! The limit is in `oce_blocks::PARAM_LIMITS` and not in the class rules, so no content id, class
//! signature or catalog tag moved with it. The pins of all classes (`blob_goldens.rs`,
//! `content_id_pin.rs`, `catalog_contract.rs`) hold that.

use crate::blob_image::{Image, VType};
use crate::blob_models::{class, input, inst, out, refusal};
use crate::expected_error::expected;
use crate::parameter_documents::{
    Param, Shape, Values, document, load, loaded, outputs_driven, param, refusal_codes, shown,
    typed, value,
};

use oce_api::{DiagCode, Engine, OcError, ParamRefusalCause, Value};
use oce_graph::blob::{BlobError, decode};
use oce_graph::{EvalContext, eval_tick};

const BLOCK: &str = "http://example.org#S.blk";
pub(crate) const H: &str = "http://example.org#S.blk.h";
const PRE_Y_START: &str = "http://example.org#S.blk.pre_y_start";
const OUT_OF_RANGE: &str = "parameter-out-of-range";

/// Values of `h` below the minimum that the source declares, the one closest to 0 first.
const NEGATIVE: [f64; 6] = [-5e-324, -f64::MIN_POSITIVE, -1e-10, -1.0, -1e300, f64::MIN];
/// Values that are not below it, the two zeros first.
const ALLOWED: [f64; 7] = [0.0, -0.0, 5e-324, 1e-10, 0.5, 1.0, f64::MAX];

/// What the inputs of a test are compared with.
pub(crate) const LIMIT: f64 = 5.0;

/// One of the four classes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Comparison {
    pub(crate) class: &'static str,
    /// Whether the output is on above the limit, and not below it.
    pub(crate) greater: bool,
    /// Whether the limit is the parameter `t`, and not the second input.
    pub(crate) threshold: bool,
}

pub(crate) const COMPARISONS: [Comparison; 4] = [
    Comparison {
        class: "CDL.Reals.Greater",
        greater: true,
        threshold: false,
    },
    Comparison {
        class: "CDL.Reals.GreaterThreshold",
        greater: true,
        threshold: true,
    },
    Comparison {
        class: "CDL.Reals.Less",
        greater: false,
        threshold: false,
    },
    Comparison {
        class: "CDL.Reals.LessThreshold",
        greater: false,
        threshold: true,
    },
];

impl Comparison {
    /// A file with one block of the class and, if there is one, `h` as `written`.
    fn written(self, h: Option<Param>) -> String {
        self.written_from(h, false)
    }

    /// The same, with the output that the block starts from.
    fn written_from(self, h: Option<Param>, pre_y_start: bool) -> String {
        let shape = Shape {
            class: self.class,
            output: ("y", "Boolean"),
            inputs: if self.threshold {
                &[("u", "Real")]
            } else {
                &[("u1", "Real"), ("u2", "Real")]
            },
        };
        let mut params = vec![value("pre_y_start", &pre_y_start.to_string())];
        if self.threshold {
            params.push(value("t", &format!("{LIMIT:?}")));
        }
        params.extend(h);
        document(&shape, &params, &[])
    }

    /// A file with `h` as a typed double that reads back to the same bits.
    fn file(self, h: f64) -> String {
        self.file_from(h, false)
    }

    /// The same, with the output that the block starts from.
    pub(crate) fn file_from(self, h: f64, pre_y_start: bool) -> String {
        let h = value("h", &typed(&format!("{h:e}"), "double"));
        self.written_from(Some(h), pre_y_start)
    }

    /// The output for each of `inputs`, a second apart from 0 on, compared with [`LIMIT`].
    pub(crate) fn run(self, engine: &mut Engine, inputs: &[f64]) -> Values {
        self.run_from(engine, 0, inputs)
    }

    /// The same from `start` on, in seconds.
    pub(crate) fn run_from(self, engine: &mut Engine, start: u32, inputs: &[f64]) -> Values {
        let mut frames = Vec::new();
        for (second, &u) in (start..).zip(inputs) {
            let driven = if self.threshold {
                vec![("u", Value::Real(u))]
            } else {
                vec![("u1", Value::Real(u)), ("u2", Value::Real(LIMIT))]
            };
            frames.extend(outputs_driven(engine, &[f64::from(second)], &driven).0);
        }
        Values(frames)
    }

    /// What the source gives for `inputs`: `y = (not pre(y) and u > t or pre(y) and u > t - h)`,
    /// and for the two `Less` classes the same with `<` and `t + h`. Below `h = 1E-10`, where its
    /// parameter `have_hysteresis` is false, `y = u > t` or `y = u < t`. `pre(y)` is `before` at
    /// the first of them. The lines are `GreaterThreshold.mo` 21, 46 and 87, `Greater.mo` 22, 46
    /// and 88, `Less.mo` 21, 45 and 85, and `LessThreshold.mo` 20, 45 and 85.
    pub(crate) fn source(self, h: f64, mut before: bool, inputs: &[f64]) -> Vec<Value> {
        let have_hysteresis = h >= 1E-10;
        let mut step = |&u: &f64| {
            before = if !have_hysteresis {
                if self.greater { u > LIMIT } else { u < LIMIT }
            } else if self.greater {
                !before && u > LIMIT || before && u > LIMIT - h
            } else {
                !before && u < LIMIT || before && u < LIMIT + h
            };
            Value::Boolean(before)
        };
        inputs.iter().map(&mut step).collect()
    }

    /// `above`, or for the two `Less` classes its mirror image at [`LIMIT`].
    pub(crate) fn inputs(self, above: &[f64]) -> Vec<f64> {
        let mirror = |u: &f64| if self.greater { *u } else { 2.0 * LIMIT - u };
        above.iter().map(mirror).collect()
    }
}

/// The input of the issue: it crosses the limit, comes back inside a band of 1, and leaves it.
const CROSSINGS: [f64; 6] = [4.0, 5.5, 4.5, 4.5, 5.5, 3.5];

fn booleans(values: [bool; 6]) -> [Value; 6] {
    values.map(Value::Boolean)
}

/// A stopped engine that was loaded with `h`.
fn stopped(comparison: Comparison, h: f64) -> Engine {
    let mut engine = loaded(&comparison.file(h));
    engine.halt().expect("halts");
    engine
}

/// The one finding of a load of `comparison` with `h`.
fn finding_of_a_load(comparison: Comparison, h: f64) -> oce_api::Diagnostic {
    let refused = load(&comparison.file(h)).err();
    let refused = refused.unwrap_or_else(|| panic!("{}: h = {h:e} loads", comparison.class));
    let [finding] = refused.diagnostics() else {
        panic!("{}: h = {h:e}: {refused:?}", comparison.class);
    };
    finding.clone()
}

#[test]
fn a_file_with_a_negative_hysteresis_is_refused_with_one_finding() {
    for comparison in COMPARISONS {
        let class = comparison.class;
        for h in NEGATIVE {
            let finding = finding_of_a_load(comparison, h);
            assert_eq!(
                finding.code,
                DiagCode::ParameterOutOfRange,
                "{class}: {h:e}"
            );
            assert_eq!(finding.severity.as_str(), "error");
            assert_eq!(finding.subject.as_deref(), Some(BLOCK));
            assert_eq!(finding.replaced(), None, "no block runs on another value");
            assert_eq!(
                finding.message,
                format!(
                    "parameter `h` on block `{class}` must be >= 0; got {}",
                    shown(h)
                )
            );
        }
        // An Integer in the file is its Real value.
        let integer = |h| comparison.written(Some(value("h", h)));
        assert_eq!(refusal_codes(&integer("-1")), [OUT_OF_RANGE], "{class}");
        assert!(load(&integer("0")).is_ok() && load(&integer("1")).is_ok());
        for lexical in ["NaN", "INF", "-INF"] {
            let document = comparison.written(Some(value("h", &typed(lexical, "double"))));
            assert_eq!(
                refusal_codes(&document),
                ["non-finite-parameter"],
                "{class}: {lexical}"
            );
        }
    }
}

#[test]
fn an_allowed_hysteresis_loads_without_a_finding_and_keeps_its_bits() {
    for comparison in COMPARISONS {
        for h in ALLOWED {
            let document = comparison.file(h);
            let (report, _) = Engine::new()
                .load_cxf(document.as_bytes())
                .unwrap_or_else(|error| panic!("{}: {h:e}: {error:?}", comparison.class));
            assert_eq!(report.warnings, []);
            let held = param(&loaded(&document), "h");
            assert!(held.bit_eq(&Value::Real(h)), "{h:e} is held as {held:?}");
        }
        // Left out, `h` is 0.
        let left_out = comparison.written(None);
        assert_eq!(
            comparison.run(&mut loaded(&left_out), &comparison.inputs(&CROSSINGS)),
            comparison.run(
                &mut loaded(&comparison.file(0.0)),
                &comparison.inputs(&CROSSINGS)
            )
        );
    }
}

/// The table of the issue for the values that load: a band of 1 holds the output, and 0 switches it
/// at every crossing. `-0.0` is 0, and the migration note offers 0 for what a negative value did.
#[test]
fn a_band_holds_the_output_and_either_zero_has_none() {
    for comparison in COMPARISONS {
        let run = |h| {
            comparison.run(
                &mut loaded(&comparison.file(h)),
                &comparison.inputs(&CROSSINGS),
            )
        };
        let held = booleans([false, true, true, true, true, false]);
        assert_eq!(run(1.0), held, "{}", comparison.class);
        let switched = booleans([false, true, false, false, true, false]);
        for zero in [0.0, -0.0] {
            assert_eq!(run(zero), switched, "{}: {zero:?}", comparison.class);
        }
    }
}

/// Every pair of a value before and a value now, near the limit and near the end of the band,
/// against the equation of the source.
#[test]
fn an_allowed_hysteresis_runs_as_the_equation_of_the_source() {
    for comparison in COMPARISONS {
        let mut on_inside_the_band = 0;
        for h in [0.0, -0.0, 1e-10, 0.5, 1.0, 3.0] {
            let edges = [LIMIT, LIMIT - h, LIMIT + h];
            let near: Vec<f64> = edges
                .iter()
                .flat_map(|edge| [edge.next_down(), *edge, edge.next_up()])
                .chain([-100.0, 0.0, 100.0])
                .collect();
            let inputs: Vec<f64> = near
                .iter()
                .flat_map(|before| near.iter().flat_map(move |now| [*before, *now]))
                .collect();
            let expected = comparison.source(h, false, &inputs);
            let ran = comparison.run(&mut loaded(&comparison.file(h)), &inputs);
            assert_eq!(ran, expected[..], "{}: {h:e}", comparison.class);
            on_inside_the_band += inputs
                .iter()
                .zip(&expected)
                .filter(|(u, y)| {
                    let past = if comparison.greater {
                        **u > LIMIT
                    } else {
                        **u < LIMIT
                    };
                    !past && y.bit_eq(&Value::Boolean(true))
                })
                .count();
        }
        assert!(on_inside_the_band > 100, "the band is reached");
    }
}

/// The findings and the values of `engine` after a refused change: as before it, and the engine
/// then runs as one that was never asked.
fn assert_unchanged(comparison: Comparison, mut engine: Engine, h: f64) {
    assert!(param(&engine, "h").bit_eq(&Value::Real(h)));
    assert!(param(&engine, "pre_y_start").bit_eq(&Value::Boolean(false)));
    assert_eq!(engine.param_findings(), []);
    let report = engine.resume().expect("resumes");
    assert!(report.warnings.is_empty());
    let inputs = comparison.inputs(&CROSSINGS);
    let fresh = comparison.run(&mut loaded(&comparison.file(h)), &inputs);
    assert_eq!(comparison.run(&mut engine, &inputs), fresh);
}

#[test]
fn a_change_to_a_negative_hysteresis_is_refused_with_the_finding_of_a_load() {
    for comparison in COMPARISONS {
        for before in [0.0, 1.0] {
            for h in NEGATIVE {
                let of_a_load = [finding_of_a_load(comparison, h)];
                let mut engine = stopped(comparison, before);
                let refused = engine.set_param(H, Value::Real(h));
                let Err(error @ OcError::ParamRange { .. }) = refused else {
                    panic!("{}: {h:e}: {refused:?}", comparison.class);
                };
                assert_eq!(error.diagnostics(), of_a_load);
                assert_unchanged(comparison, engine, before);
            }
        }
        for h in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut engine = stopped(comparison, 1.0);
            let refused = engine.set_param(H, Value::Real(h));
            let Err(error @ OcError::ParamRange { .. }) = refused else {
                panic!("{}: {h}: {refused:?}", comparison.class);
            };
            let codes: Vec<DiagCode> = error.diagnostics().iter().map(|d| d.code).collect();
            assert_eq!(codes, [DiagCode::NonFiniteParameter], "{h}");
            assert_unchanged(comparison, engine, 1.0);
        }
    }
}

/// A list is refused whole: the sound change beside the negative hysteresis is not made, and the
/// refusal names the hysteresis alone.
#[test]
fn a_list_with_a_negative_hysteresis_is_refused_whole_and_names_it_alone() {
    for comparison in COMPARISONS {
        for h in NEGATIVE {
            let of_a_load = [finding_of_a_load(comparison, h)];
            let mut list = [(PRE_Y_START, Value::Boolean(true)), (H, Value::Real(h))];
            for _ in 0..2 {
                list.reverse();
                let mut engine = stopped(comparison, 1.0);
                let refused = engine.set_params(&list);
                let Err(OcError::ParamsRefused { source, .. }) = refused else {
                    panic!("{}: {h:e}: {refused:?}", comparison.class);
                };
                let refusals: Vec<_> = source.refusals().collect();
                assert_eq!(refusals.len(), 1);
                assert_eq!(refusals[0].cause, ParamRefusalCause::Range);
                assert_eq!(refusals[0].paths, [H]);
                assert_eq!(refusals[0].findings, of_a_load);
                assert_unchanged(comparison, engine, 1.0);
            }
        }
    }
}

#[test]
fn a_change_to_an_allowed_hysteresis_runs_as_a_file_with_it() {
    for comparison in COMPARISONS {
        let inputs = comparison.inputs(&CROSSINGS);
        for h in ALLOWED {
            let of_a_file = comparison.run(&mut loaded(&comparison.file(h)), &inputs);
            // From a block without a band, which holds no state, and from one with a band.
            for before in [0.0, 0.25] {
                for in_a_list in [false, true] {
                    let mut engine = stopped(comparison, before);
                    if in_a_list {
                        let report = engine.set_params(&[(H, Value::Real(h))]);
                        assert_eq!(report.expect("accepted").findings, []);
                    } else {
                        engine.set_param(H, Value::Real(h)).expect("accepted");
                    }
                    assert!(param(&engine, "h").bit_eq(&Value::Real(h)), "{h:e}");
                    assert_eq!(engine.resume().expect("resumes").warnings, []);
                    let ran = comparison.run(&mut engine, &inputs);
                    assert_eq!(ran, of_a_file, "{}: {before} to {h:e}", comparison.class);
                }
            }
        }
    }
}

/// What a host shows beside `h` is what the engine enforces.
#[test]
fn the_declared_bound_of_the_hysteresis_is_the_limit() {
    for comparison in COMPARISONS {
        let engine = loaded(&comparison.file(1.0));
        let rows = engine.params().to_vec();
        let row = rows.iter().find(|(path, ..)| path == H).expect("a row");
        let bits = row.2.min.map(f64::to_bits);
        assert_eq!((bits, row.2.max), (Some(0.0_f64.to_bits()), None));
    }
}

/// A program of one threshold block with `h`, between a boundary input and output.
fn program(comparison: Comparison, h: f64) -> Image {
    let params = [("t", Value::Real(LIMIT)), ("h", Value::Real(h))];
    let mut image = Image::new();
    image.classes = vec![class(comparison.class)];
    image.connectors = 2;
    image.instances = vec![inst(0, comparison.class, &params, &[0], &[1])];
    image.schedule = vec![0];
    image.inputs = vec![input("urn:test:u", VType::Real, &[0])];
    image.outputs = vec![out("urn:test:y", 1)];
    image
}

/// The output of a decoded program for `inputs`, a second apart.
fn program_run(image: &Image, inputs: &[f64]) -> Values {
    let bytes = image.to_bytes();
    let mut decoded = decode(&bytes).expect("the program decodes");
    let mut previous = None;
    let mut frames = Vec::new();
    for (second, &u) in (0_u32..).zip(inputs) {
        let time = f64::from(second);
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
        frames.push(decoded.state.values[1].clone());
    }
    Values(frames)
}

#[test]
fn a_program_is_not_held_to_the_limit_and_its_block_runs_as_with_zero() {
    for comparison in COMPARISONS.into_iter().filter(|each| each.threshold) {
        // The second 5.5 tells a block that ignores a negative `h` from one that shifts the limit
        // by it while the output is on.
        let inputs = comparison.inputs(&[4.0, 5.5, 5.5, 4.5, 4.5, 3.5]);
        let run = |h| program_run(&program(comparison, h), &inputs);
        for h in NEGATIVE {
            assert_eq!(run(h), run(0.0), "{}: {h:e}", comparison.class);
        }
        assert_ne!(run(1.0), run(0.0), "a band shows in this run");
        for h in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                refusal(&program(comparison, h)),
                expected!(BlobError::NonFiniteParameter {
                    block: 0,
                    parameter: 1
                })
            );
        }
    }
}
