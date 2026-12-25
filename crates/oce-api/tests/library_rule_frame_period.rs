//! A declared frame period on five published fault rules (`docs/design/declared-frame-period.md`
//! §8): a host that declares the step it runs a rule at gets every output bit for bit as without a
//! period, in a fraction of the state.
//!
//! The graphs are open-control-library's, copied and never edited
//! (`fixtures/library_rules/README.md` has the commit and each content id). Together they hold 21
//! moving windows from 120 s to 3600 s. The library runs its own vectors; the inputs here are
//! generated, so that every boundary output takes both of its values and crosses its thresholds
//! on frames that a small error in a window would move.

use oce_api::{Engine, EngineOptions, ExecutionMode, FramePeriod, RuntimeWarningCode, Value};

const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

/// Frames of one run: three swells of the generated inputs.
const FRAMES: u64 = 1800;

/// One generated input: a level, and what is added to it when the swell is at its middle.
struct Signal {
    /// The end of the input's path.
    input: &'static str,
    level: f64,
    /// A slow move away from the level.
    drift: f64,
    /// A swing to both sides of the level.
    swing: f64,
    /// Frames on one side before the swing goes to the other.
    half_cycle: u64,
}

struct Rule {
    id: &'static str,
    cxf: &'static [u8],
    /// The content id in the library's receipt of the rule.
    content_id: &'static str,
    /// The step the library runs the rule's vectors at, in seconds.
    step: f64,
    /// The rule's moving windows, in seconds.
    windows: &'static [f64],
    signals: &'static [Signal],
}

const fn steady(input: &'static str, level: f64) -> Signal {
    Signal {
        input,
        level,
        drift: 0.0,
        swing: 0.0,
        half_cycle: 1,
    }
}

const RULES: [Rule; 5] = [
    Rule {
        id: "AHU-0022",
        cxf: include_bytes!("fixtures/library_rules/AHU-0022/graph.cxf.jsonld"),
        content_id: "oce:canon1:697ac3c5abab738454054e797b0ccebba427d5533170fa6b6238c32713825e4c",
        step: 30.0,
        windows: &[120.0, 900.0, 900.0, 900.0],
        signals: &[Signal {
            input: ".Supply_Air_Temperature_Sensor",
            level: 13.0,
            drift: 0.0,
            swing: 1.3,
            half_cycle: 10,
        }],
    },
    Rule {
        id: "VAV-0005",
        cxf: include_bytes!("fixtures/library_rules/VAV-0005/graph.cxf.jsonld"),
        content_id: "oce:canon1:97aa83c254990e8eb0e3950679b75cccd88e2019b85edd2fe20926601db89581",
        step: 60.0,
        windows: &[1800.0; 3],
        signals: &[Signal {
            input: ".Damper_Position_Sensor__Damper",
            level: 50.0,
            drift: 0.0,
            swing: 5.0,
            half_cycle: 2,
        }],
    },
    Rule {
        id: "HW-0011",
        cxf: include_bytes!("fixtures/library_rules/HW-0011/graph.cxf.jsonld"),
        content_id: "oce:canon1:12b67e2abf2793908c7eb654594ecae0a2a517769526235eb40d11867eaa806f",
        step: 60.0,
        windows: &[1800.0; 6],
        signals: &[
            Signal {
                input: ".Firing_Rate_Sensor",
                level: 50.0,
                drift: 0.0,
                swing: 7.5,
                half_cycle: 2,
            },
            Signal {
                input: ".Leaving_Hot_Water_Temperature_Sensor",
                level: 80.0,
                drift: 0.0,
                swing: 1.5,
                half_cycle: 3,
            },
            steady(".Leaving_Hot_Water_Temperature_Setpoint", 80.0),
        ],
    },
    Rule {
        id: "VFD-0004",
        cxf: include_bytes!("fixtures/library_rules/VFD-0004/graph.cxf.jsonld"),
        content_id: "oce:canon1:5f04f3ca5360d32fa8afb4bb231eaec0a41d4264e2423bba0425c63e02fc2b22",
        step: 60.0,
        windows: &[900.0; 6],
        signals: &[
            Signal {
                input: ".Motor_Speed_Sensor",
                level: 60.0,
                drift: 0.0,
                swing: 5.0,
                half_cycle: 1,
            },
            Signal {
                input: ".Sensor__process",
                level: 100.0,
                drift: 0.0,
                swing: 10.0,
                half_cycle: 1,
            },
            steady(".Setpoint__process", 100.0),
        ],
    },
    Rule {
        id: "SYS-0006",
        cxf: include_bytes!("fixtures/library_rules/SYS-0006/graph.cxf.jsonld"),
        content_id: "oce:canon1:754cc5fc3bb32f4d7a606d9f34edc70efb2ce28636da40414bcbd45d3a92b7a0",
        step: 60.0,
        windows: &[3600.0; 2],
        signals: &[
            Signal {
                input: ".Sensor__physical",
                level: 20.0,
                drift: 1.5,
                swing: 3.0,
                half_cycle: 1,
            },
            steady(".Sensor__virtual", 20.0),
        ],
    },
];

/// A small seeded generator of values in `[0, 1)` (xorshift64*).
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }
}

impl Rule {
    fn load(&self, mode: ExecutionMode, period: Option<f64>) -> Engine {
        let mut options = EngineOptions::default();
        options.execution_mode = mode;
        options.frame_period = period.map(|seconds| FramePeriod::from_seconds(seconds).unwrap());
        let mut engine = Engine::with_options(options);
        let (report, _) = engine.load_cxf(self.cxf).unwrap();
        assert!(report.warnings.is_empty(), "{}: {report:?}", self.id);
        engine
    }

    /// The frames of one run: the time each is stamped with and its inputs in slot order. A stamp
    /// lies up to `off` of a step from its plan.
    fn frames(&self, off: f64) -> Vec<(f64, Vec<Value>)> {
        let engine = self.load(ExecutionMode::Reference, None);
        let signals: Vec<&Signal> = engine
            .input_definitions()
            .unwrap()
            .iter()
            .map(|definition| {
                let mut named = self
                    .signals
                    .iter()
                    .filter(|signal| definition.path.ends_with(signal.input));
                let signal = named.next().expect("a signal for every input");
                assert!(named.next().is_none(), "{}: {}", self.id, definition.path);
                signal
            })
            .collect();
        assert_eq!(signals.len(), self.signals.len());
        let mut stream = Stream(0x9e37_79b9_7f4a_7c15);
        (0..FRAMES)
            .map(|k| {
                // From nothing to twice the middle and back, three times in a run.
                let swell = 1.0 + (std::f64::consts::TAU * k as f64 / 600.0).sin();
                let values = signals
                    .iter()
                    .map(|signal| {
                        let side = if (k / signal.half_cycle).is_multiple_of(2) {
                            1.0
                        } else {
                            -1.0
                        };
                        let swing = signal.swing * side * (0.6 + 0.8 * stream.next());
                        Value::Real(signal.level + swell * (signal.drift + swing))
                    })
                    .collect();
                let plan = (k + 1) as f64;
                (
                    self.step * (plan + off * (2.0 * stream.next() - 1.0)),
                    values,
                )
            })
            .collect()
    }
}

/// What a host sees of a run: the bits of every boundary output after every frame, and each
/// warning with the frame it came in.
struct Run {
    outputs: Vec<Vec<bool>>,
    warnings: Vec<(usize, u32, RuntimeWarningCode)>,
}

fn run(mut engine: Engine, frames: &[(f64, Vec<Value>)]) -> Run {
    let slots = engine.frame_slots().unwrap();
    let mut run = Run {
        outputs: Vec::with_capacity(frames.len()),
        warnings: Vec::new(),
    };
    for (index, (time, values)) in frames.iter().enumerate() {
        let frame = engine.execute_slots(&slots, *time, values).unwrap();
        let outputs = frame.outputs().map(|value| match value {
            Value::Boolean(value) => *value,
            other => panic!("a fault rule reports Booleans, not {other:?}"),
        });
        run.outputs.push(outputs.collect());
        let warnings = frame.diagnostics().iter();
        run.warnings
            .extend(warnings.map(|warning| (index, warning.block_index, warning.code)));
    }
    run
}

/// The state words of a window of `delta` seconds, from the design note: six, and two for each
/// history slot and each of four spare ones.
fn window_words(delta: f64, period: Option<f64>) -> usize {
    let undeclared = (2.0 * delta.ceil()).clamp(2_048.0, 131_072.0);
    let slots = period.map_or(undeclared, |period| {
        undeclared.min(((2.0 * delta / period).ceil() + 1.0).max(8.0))
    });
    6 + 2 * (slots as usize + 4)
}

#[test]
fn each_graph_is_the_published_rule_and_its_windows_shrink_to_its_step() {
    let mut all = Vec::new();
    for rule in &RULES {
        for mode in MODES {
            let undeclared = rule.load(mode, None);
            let declared = rule.load(mode, Some(rule.step));
            for engine in [&undeclared, &declared] {
                let id = engine.content_id().unwrap().to_string();
                assert_eq!(id, rule.content_id, "{}", rule.id);
            }
            // Nothing but the windows changes its length, so the snapshots differ by their words.
            let words = |period| -> usize {
                let windows = rule.windows.iter();
                windows.map(|&delta| window_words(delta, period)).sum()
            };
            let (before, after) = (words(None), words(Some(rule.step)));
            assert_eq!(
                undeclared.state_snapshot_len().unwrap() - declared.state_snapshot_len().unwrap(),
                8 * (before - after),
                "{}",
                rule.id
            );
            all.push((rule.id, before, after));
        }
    }
    all.dedup();
    assert_eq!(
        all,
        [
            ("AHU-0022", 16_440, 440),
            ("VAV-0005", 21_642, 408),
            ("HW-0011", 43_284, 816),
            ("VFD-0004", 24_660, 456),
            ("SYS-0006", 28_828, 512),
        ]
    );
}

#[test]
fn a_declared_step_changes_no_output_of_a_rule_for_planned_and_for_uneven_frames() {
    for rule in &RULES {
        for off in [0.0, 0.25, 0.45] {
            let frames = rule.frames(off);
            assert!(frames.windows(2).all(|pair| pair[0].0 < pair[1].0));
            for mode in MODES {
                let context = format!("{} at up to {off} of a step, {mode:?}", rule.id);
                let undeclared = run(rule.load(mode, None), &frames);
                let declared = run(rule.load(mode, Some(rule.step)), &frames);
                assert!(declared.outputs == undeclared.outputs, "{context}");
                assert_eq!(declared.warnings, [], "{context}");
                assert_eq!(undeclared.warnings, [], "{context}");
                // Every output takes both values, or the comparison would show little.
                for slot in 0..undeclared.outputs[0].len() {
                    let raised = undeclared.outputs.iter().filter(|row| row[slot]).count();
                    assert!(
                        (50..undeclared.outputs.len() - 50).contains(&raised),
                        "{context}: output {slot} is raised in {raised} frames"
                    );
                }
            }
        }
    }
}

#[test]
fn a_period_five_times_the_step_changes_an_output_of_every_rule_after_a_warning() {
    for rule in &RULES {
        let frames = rule.frames(0.0);
        for mode in MODES {
            let exact = run(rule.load(mode, None), &frames);
            let wrong = run(rule.load(mode, Some(5.0 * rule.step)), &frames);
            let rows = exact.outputs.iter().zip(&wrong.outputs);
            let first = rows.clone().position(|(a, b)| a != b);
            let changed = rows.filter(|(a, b)| a != b).count();
            // Each window that coalesces says so once, in the third frame: the first with a
            // checkpoint two before it. A window with the fewest slots there are, 8, still tells
            // every frame apart when it holds no more than 8 of them.
            let coalescing = rule.windows.iter().filter(|&&delta| {
                let slots = (window_words(delta, Some(5.0 * rule.step)) - 6) / 2 - 4;
                2.0 * delta / slots as f64 > 2.0 * rule.step
            });
            assert_eq!(wrong.warnings.len(), coalescing.count(), "{}", rule.id);
            for (frame, _, code) in &wrong.warnings {
                assert_eq!(*code, RuntimeWarningCode::MovingAverageCoalesced);
                assert_eq!(*frame, 2, "{}", rule.id);
            }
            let first = first.unwrap_or_else(|| panic!("{}: no output changed", rule.id));
            assert!(first > 2 && changed > 0, "{}: {first}, {changed}", rule.id);
        }
    }
}
