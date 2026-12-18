//! The recorded response of every class that stores a previous-time word, through the facade
//! (issue #1164, step #1230).
//!
//! The frame driver now computes each frame's step, and the words retire class by class in the
//! steps that follow. No arithmetic changes, so each of those steps must leave these recordings
//! byte-identical: they are the "before" bits, taken while every class still computed its step
//! from its own word. One file per case under `fixtures/previous_time_class_bits/`, one line per
//! accepted frame: the phase, the frame time and every input and output as hex bits.
//!
//! Each case is one block of the class between model inputs and outputs, driven by a seeded
//! sequence that covers what could tell a stored word from the driver's clock:
//!
//! - a first frame at a time other than zero, repeated times and irregular steps;
//! - a snapshot taken mid-sequence and restored into a second engine, which then carries on;
//! - a checkpoint restored into the same engine three frames later, followed by six frames with
//!   other inputs;
//! - `halt`, `set_param` and `resume`, which re-seed the state and restart the clock, followed by
//!   a first frame at an earlier time than the last one.
//!
//! The sequence is run in Reference execution and again in Checked execution (the inputs are
//! finite, so no frame is refused), and both must give the recorded bits. Regenerate only when a
//! change is meant to move a class's response: `OCE_BLESS_PREVIOUS_TIME_CLASS_BITS=1 cargo nextest
//! run -p oce-api --test facade -E 'test(previous_time_class_bits)'`.

use std::fmt::Write as _;
use std::path::PathBuf;

use oce_api::{Engine, ExecutionMode, Value};

const M: &str = "http://example.org#m";
const CDL: &str = "Buildings.Controls.OBC.CDL";

/// How a model input is driven.
#[derive(Clone, Copy)]
enum Drive {
    /// A Real in `[lo, hi]`, redrawn every frame.
    Real(f64, f64),
    /// A Real in `[lo, hi]` that keeps its value with probability 5/6.
    Held(f64, f64),
    /// A Boolean that keeps its value with probability 3/4.
    Level,
}

struct Case {
    /// The fixture's file stem.
    name: &'static str,
    /// The class after `Buildings.Controls.OBC.CDL.`.
    class: &'static str,
    /// Parameters as `(name, XSD type, literal)`; `string` marks an enumeration member.
    params: &'static [(&'static str, &'static str, &'static str)],
    /// One drive per input, in the class's declared port order.
    inputs: &'static [Drive],
    /// The kind of each output, in the class's declared port order.
    outputs: &'static [&'static str],
    /// The parameter `set_param` changes before `resume`, and its new value.
    retune: (&'static str, f64),
}

const PI: (&str, &str, &str) = (
    "controllerType",
    "string",
    "Buildings.Controls.OBC.CDL.Types.SimpleController.PI",
);
const PD: (&str, &str, &str) = (
    "controllerType",
    "string",
    "Buildings.Controls.OBC.CDL.Types.SimpleController.PD",
);
const PID: (&str, &str, &str) = (
    "controllerType",
    "string",
    "Buildings.Controls.OBC.CDL.Types.SimpleController.PID",
);
const ERROR: Drive = Drive::Real(-2.0, 2.0);

const CASES: &[Case] = &[
    Case {
        name: "logical_timer",
        class: "Logical.Timer",
        params: &[("t", "double", "1.25")],
        inputs: &[Drive::Level],
        outputs: &["Real", "Boolean"],
        retune: ("t", 0.5),
    },
    Case {
        name: "logical_timer_accumulating",
        class: "Logical.TimerAccumulating",
        params: &[("t", "double", "1.5")],
        inputs: &[Drive::Level, Drive::Level],
        outputs: &["Real", "Boolean"],
        retune: ("t", 0.75),
    },
    Case {
        name: "logical_true_delay",
        class: "Logical.TrueDelay",
        params: &[("delayTime", "double", "0.75")],
        inputs: &[Drive::Level],
        outputs: &["Boolean"],
        retune: ("delayTime", 0.3),
    },
    Case {
        name: "logical_true_false_hold",
        class: "Logical.TrueFalseHold",
        params: &[
            ("trueHoldDuration", "double", "1.0"),
            ("falseHoldDuration", "double", "0.6"),
        ],
        inputs: &[Drive::Level],
        outputs: &["Boolean"],
        retune: ("trueHoldDuration", 0.4),
    },
    Case {
        name: "logical_true_hold_with_reset",
        class: "Logical.TrueHoldWithReset",
        params: &[("duration", "double", "1.1")],
        inputs: &[Drive::Level, Drive::Level],
        outputs: &["Boolean"],
        retune: ("duration", 0.45),
    },
    Case {
        name: "logical_variable_pulse",
        class: "Logical.VariablePulse",
        params: &[("period", "double", "1.7")],
        inputs: &[Drive::Held(0.1, 0.9)],
        outputs: &["Boolean"],
        retune: ("period", 0.9),
    },
    Case {
        name: "logical_proof",
        class: "Logical.Proof",
        params: &[
            ("debounce", "double", "0.4"),
            ("feedbackDelay", "double", "0.9"),
        ],
        inputs: &[Drive::Level, Drive::Level],
        outputs: &["Boolean", "Boolean"],
        retune: ("feedbackDelay", 0.5),
    },
    Case {
        name: "integers_stage",
        class: "Integers.Stage",
        params: &[("n", "integer", "4"), ("holdDuration", "double", "0.8")],
        inputs: &[Drive::Real(0.0, 1.0)],
        outputs: &["Integer"],
        retune: ("holdDuration", 0.35),
    },
    Case {
        name: "reals_integrator_with_reset",
        class: "Reals.IntegratorWithReset",
        params: &[("k", "double", "0.7"), ("y_start", "double", "0.25")],
        inputs: &[ERROR, ERROR, Drive::Level],
        outputs: &["Real"],
        retune: ("k", 1.3),
    },
    Case {
        name: "reals_derivative",
        class: "Reals.Derivative",
        params: &[("y_start", "double", "0.1")],
        inputs: &[ERROR, Drive::Real(0.2, 1.5), ERROR],
        outputs: &["Real"],
        retune: ("y_start", -0.2),
    },
    Case {
        name: "reals_limit_slew_rate",
        class: "Reals.LimitSlewRate",
        params: &[
            ("raisingSlewRate", "double", "0.9"),
            ("fallingSlewRate", "double", "-0.6"),
            ("Td", "double", "0.3"),
        ],
        inputs: &[ERROR],
        outputs: &["Real"],
        retune: ("raisingSlewRate", 0.4),
    },
    Case {
        name: "reals_ramp",
        class: "Reals.Ramp",
        params: &[
            ("raisingSlewRate", "double", "0.9"),
            ("fallingSlewRate", "double", "-0.6"),
            ("Td", "double", "0.3"),
        ],
        inputs: &[ERROR, Drive::Level],
        outputs: &["Real"],
        retune: ("raisingSlewRate", 0.4),
    },
    Case {
        name: "reals_moving_average",
        class: "Reals.MovingAverage",
        params: &[("delta", "double", "2.5")],
        inputs: &[ERROR],
        outputs: &["Real"],
        retune: ("delta", 1.2),
    },
    Case {
        name: "reals_pid_pi",
        class: "Reals.PID",
        params: &[PI, ("Ti", "double", "0.8")],
        inputs: &[ERROR, ERROR],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
    Case {
        name: "reals_pid_pd",
        class: "Reals.PID",
        params: &[PD, ("Td", "double", "0.2")],
        inputs: &[ERROR, ERROR],
        outputs: &["Real"],
        retune: ("Td", 0.12),
    },
    Case {
        name: "reals_pid_pid",
        class: "Reals.PID",
        params: &[PID, ("Ti", "double", "0.8"), ("Td", "double", "0.2")],
        inputs: &[ERROR, ERROR],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
    Case {
        name: "reals_pid_with_reset_pi",
        class: "Reals.PIDWithReset",
        params: &[PI, ("Ti", "double", "0.8")],
        inputs: &[ERROR, ERROR, Drive::Level],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
    Case {
        name: "reals_pid_with_reset_pd",
        class: "Reals.PIDWithReset",
        params: &[PD, ("Td", "double", "0.2")],
        inputs: &[ERROR, ERROR, Drive::Level],
        outputs: &["Real"],
        retune: ("Td", 0.12),
    },
    Case {
        name: "reals_pid_with_reset_pid",
        class: "Reals.PIDWithReset",
        params: &[PID, ("Ti", "double", "0.8"), ("Td", "double", "0.2")],
        inputs: &[ERROR, ERROR, Drive::Level],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
];

/// The class's port names from the block library, so a document cannot mis-order them.
fn ports(case: &Case) -> &'static oce_blocks::port_names::ClassPortNames {
    let path = format!("CDL.{}", case.class);
    let names = oce_blocks::port_names::port_names(&path)
        .unwrap_or_else(|| panic!("{path} has port names"));
    assert_eq!(names.inputs.len(), case.inputs.len(), "{path} inputs");
    assert_eq!(names.outputs.len(), case.outputs.len(), "{path} outputs");
    names
}

/// One block `b` of the case's class: model input `in_<port>` wired to each input, and each
/// output wired to model output `out_<port>`.
fn document(case: &Case) -> String {
    let names = ports(case);
    let refs = |ids: &[String]| -> String {
        ids.iter()
            .map(|id| format!(r#"{{ "@id": "{M}.{id}" }}"#))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let port = |id: &str, kind: &str, direction: &str, to: Option<&str>| -> String {
        let link = to.map_or(String::new(), |to| {
            format!(r#", "S231:isConnectedTo": [{{ "@id": "{M}.{to}" }}]"#)
        });
        format!(
            r#"{{ "@id": "{M}.{id}", "@type": "S231:{kind}{direction}", "S231:isOfDataType": {{ "@id": "S231:{kind}" }}, "S231:label": "{id}"{link} }}"#
        )
    };
    let kind = |drive: &Drive| match drive {
        Drive::Real(..) | Drive::Held(..) => "Real",
        Drive::Level => "Boolean",
    };
    let model_inputs: Vec<String> = names.inputs.iter().map(|p| format!("in_{p}")).collect();
    let model_outputs: Vec<String> = names.outputs.iter().map(|p| format!("out_{p}")).collect();
    let block_inputs: Vec<String> = names.inputs.iter().map(|p| format!("b.{p}")).collect();
    let block_outputs: Vec<String> = names.outputs.iter().map(|p| format!("b.{p}")).collect();
    let params: Vec<String> = case
        .params
        .iter()
        .map(|(name, ..)| format!("b.{name}"))
        .collect();
    let mut graph = vec![
        format!(
            r#"{{ "@id": "{M}", "@type": "S231:Block", "S231:label": "m", "S231:containsBlock": [{}], "S231:hasInput": [{}], "S231:hasOutput": [{}] }}"#,
            refs(&["b".to_owned()]),
            refs(&model_inputs),
            refs(&model_outputs)
        ),
        format!(
            r#"{{ "@id": "{M}.b", "@type": "http://example.org#{CDL}.{}", "S231:label": "b", "S231:hasParameter": [{}], "S231:hasInput": [{}], "S231:hasOutput": [{}] }}"#,
            case.class,
            refs(&params),
            refs(&block_inputs),
            refs(&block_outputs)
        ),
    ];
    for (name, xsd, literal) in case.params {
        // An enumeration member is a plain string; every other value is a typed literal.
        let value = if *xsd == "string" {
            format!(r#""{literal}""#)
        } else {
            format!(
                r#"{{ "@value": "{literal}", "@type": "http://www.w3.org/2001/XMLSchema#{xsd}" }}"#
            )
        };
        graph.push(format!(
            r#"{{ "@id": "{M}.b.{name}", "S231:value": {value} }}"#
        ));
    }
    for (i, drive) in case.inputs.iter().enumerate() {
        graph.push(port(
            &model_inputs[i],
            kind(drive),
            "Input",
            Some(&block_inputs[i]),
        ));
        graph.push(port(&block_inputs[i], kind(drive), "Input", None));
    }
    for (i, kind) in case.outputs.iter().enumerate() {
        graph.push(port(
            &block_outputs[i],
            kind,
            "Output",
            Some(&model_outputs[i]),
        ));
        graph.push(port(&model_outputs[i], kind, "Output", None));
    }
    format!(
        r#"{{ "@context": {{ "S231": "http://data.ashrae.org/S231#" }}, "@graph": [
{}
] }}"#,
        graph.join(",\n")
    )
}

/// SplitMix64: a fixed, dependency-free stream per case.
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A value in `[0, 1)` with 53 random bits.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// The next frame's step: a repeated time one draw in six, otherwise a fixed short or long
    /// step or an irregular one.
    fn step(&mut self) -> f64 {
        match self.next() % 6 {
            0 => 0.0,
            1 => 0.25,
            2 => 0.1,
            3 => 1.9,
            _ => 0.05 + self.unit(),
        }
    }
}

struct Run<'a> {
    case: &'a Case,
    stream: Stream,
    levels: Vec<bool>,
    held: Vec<f64>,
    time: f64,
    lines: String,
}

impl Run<'_> {
    /// Draw the frame's inputs, execute it at the current time and record it under `phase`.
    fn frame(&mut self, engine: &mut Engine, phase: &str) {
        let names = ports(self.case);
        let mut inputs = Vec::new();
        for (i, drive) in self.case.inputs.iter().enumerate() {
            let value = match *drive {
                Drive::Real(lo, hi) => Value::Real(lo + (hi - lo) * self.stream.unit()),
                Drive::Held(lo, hi) => {
                    if self.stream.next().is_multiple_of(6) {
                        self.held[i] = lo + (hi - lo) * self.stream.unit();
                    }
                    Value::Real(self.held[i])
                }
                Drive::Level => {
                    if self.stream.next().is_multiple_of(4) {
                        self.levels[i] = !self.levels[i];
                    }
                    Value::Boolean(self.levels[i])
                }
            };
            inputs.push((format!("{M}.in_{}", names.inputs[i]), value));
        }
        let borrowed: Vec<(&str, Value)> = inputs
            .iter()
            .map(|(path, value)| (path.as_str(), value.clone()))
            .collect();
        let name = self.case.name;
        let plan = engine
            .prepare_frame(self.time, &borrowed)
            .unwrap_or_else(|error| panic!("{name} {phase} prepares at {}: {error:?}", self.time));
        let done = engine
            .execute_frame(plan)
            .unwrap_or_else(|error| panic!("{name} {phase} executes at {}: {error:?}", self.time));
        write!(self.lines, "{phase}\t{:016x}", self.time.to_bits()).unwrap();
        for (_, value) in &inputs {
            write!(self.lines, "\t{}", bits(value)).unwrap();
        }
        for port in names.outputs {
            let path = format!("{M}.out_{port}");
            let value = done
                .outputs()
                .iter()
                .find(|(output, _)| *output == path)
                .map(|(_, value)| value)
                .unwrap_or_else(|| panic!("{name}: output {path}"));
            write!(self.lines, "\t{}", bits(value)).unwrap();
        }
        self.lines.push('\n');
    }

    /// `count` frames, each after a drawn step.
    fn frames(&mut self, engine: &mut Engine, phase: &str, count: usize) {
        for _ in 0..count {
            self.time += self.stream.step();
            self.frame(engine, phase);
        }
    }
}

fn bits(value: &Value) -> String {
    match value {
        Value::Real(x) => format!("r:{:016x}", x.to_bits()),
        Value::Boolean(b) => format!("b:{}", u8::from(*b)),
        Value::Integer(n) => format!("i:{n}"),
        other => panic!("unexpected value {other:?}"),
    }
}

fn loaded(case: &Case, mode: ExecutionMode) -> Engine {
    let text = document(case);
    let mut engine = Engine::with_execution_mode(mode);
    engine
        .load_cxf(text.as_bytes())
        .unwrap_or_else(|error| panic!("{} loads: {error:?}\n{text}", case.name));
    engine
}

/// The whole sequence of one case in one execution mode.
fn record(index: usize, case: &Case, mode: ExecutionMode) -> String {
    let mut run = Run {
        case,
        stream: Stream(0x1164_0000 + index as u64),
        levels: vec![false; case.inputs.len()],
        held: vec![0.5; case.inputs.len()],
        // A first frame away from zero, negative for the odd cases.
        time: if index.is_multiple_of(2) { 3.5 } else { -7.25 },
        lines: String::new(),
    };
    let mut engine = loaded(case, mode);
    run.frame(&mut engine, "first");
    run.frames(&mut engine, "run", 9);

    // A snapshot mid-sequence continues in a second engine.
    let snapshot = engine.state_snapshot().expect("a snapshot");
    let mut engine = loaded(case, mode);
    engine
        .restore_state(&snapshot)
        .unwrap_or_else(|error| panic!("{} restores: {error:?}", case.name));
    run.frames(&mut engine, "restored", 8);

    // Three frames, then back to the checkpoint before them and six others from there.
    let checkpoint = engine.checkpoint().expect("a checkpoint");
    let time = run.time;
    run.frames(&mut engine, "ahead", 3);
    engine
        .restore_checkpoint(&checkpoint)
        .unwrap_or_else(|error| panic!("{} rewinds: {error:?}", case.name));
    run.time = time;
    run.frames(&mut engine, "rewound", 6);

    // A parameter edit re-seeds the state and restarts the clock, at an earlier time.
    engine.halt().expect("halts");
    let (name, value) = case.retune;
    engine
        .set_param(&format!("{M}.b.{name}"), Value::Real(value))
        .unwrap_or_else(|error| panic!("{} sets {name}: {error:?}", case.name));
    engine.resume().expect("resumes");
    run.time -= 4.0;
    run.frame(&mut engine, "resumed-first");
    run.frames(&mut engine, "resumed", 9);
    run.lines
}

fn fixture(case: &Case) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/previous_time_class_bits")
        .join(format!("{}.tsv", case.name))
}

#[test]
fn every_class_with_a_previous_time_word_reproduces_its_recorded_bits() {
    let bless = oce_bless::enabled("OCE_BLESS_PREVIOUS_TIME_CLASS_BITS");
    let mut moved = Vec::new();
    for (index, case) in CASES.iter().enumerate() {
        let reference = record(index, case, ExecutionMode::Reference);
        assert_eq!(
            record(index, case, ExecutionMode::Checked),
            reference,
            "{}: Checked execution differs from Reference on finite inputs",
            case.name
        );
        let path = fixture(case);
        if bless {
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("the fixture folder");
            std::fs::write(&path, &reference).expect("writes the fixture");
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(reference.as_str()) {
            moved.push(case.name);
        }
    }
    assert!(
        moved.is_empty(),
        "recorded bits moved or are missing for {moved:?}; a step of issue #1164 changes no \
         arithmetic, so find the difference before blessing \
         (OCE_BLESS_PREVIOUS_TIME_CLASS_BITS=1)"
    );
}

#[test]
fn the_recorded_sequences_exercise_what_they_claim() {
    for (index, case) in CASES.iter().enumerate() {
        let lines = record(index, case, ExecutionMode::Reference);
        let rows: Vec<Vec<&str>> = lines.lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(rows.len(), 37, "{}", case.name);
        let time = |row: &Vec<&str>| f64::from_bits(u64::from_str_radix(row[1], 16).unwrap());
        assert_ne!(time(&rows[0]), 0.0, "{}: first frame at zero", case.name);
        let repeats = rows
            .windows(2)
            .filter(|pair| pair[0][0] != "ahead" && time(&pair[0]) == time(&pair[1]))
            .count();
        assert!(repeats >= 2, "{}: {repeats} repeated times", case.name);
        let resumed = rows
            .iter()
            .position(|row| row[0] == "resumed-first")
            .unwrap();
        assert!(
            time(&rows[resumed]) < time(&rows[resumed - 1]),
            "{}: the resumed run starts earlier",
            case.name
        );
        // Every output column takes more than one value, so the recording can tell a change.
        let first_output = 2 + case.inputs.len();
        for column in first_output..rows[0].len() {
            let distinct: std::collections::BTreeSet<&str> =
                rows.iter().map(|row| row[column]).collect();
            assert!(
                distinct.len() > 1,
                "{}: output column {column} is constant",
                case.name
            );
        }
    }
}
