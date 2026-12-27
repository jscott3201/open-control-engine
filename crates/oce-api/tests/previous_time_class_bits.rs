//! The recorded response of every class that stored a previous-time word, through the facade
//! (issue #1164).
//!
//! The frame driver computes each frame's step, and the words have retired (issues #1231 and
//! #1232). That change moved no arithmetic, so these recordings stayed byte-identical: they are the
//! "before" bits, taken while every class still computed its step from its own word. One file
//! per case under `fixtures/previous_time_class_bits/`, one line per accepted frame: the phase,
//! the frame time, every input and output as hex bits, and the class's state words other than
//! the previous-time words it had (`state_words`).
//!
//! Each case is one block of the class between model inputs and outputs, driven by a seeded
//! sequence that covers what could tell a stored word from the driver's clock:
//!
//! - a first frame at a time other than zero, repeated times and irregular steps (steps of whole
//!   quarters of a second for the Boolean classes that accumulate them, so that a timer meets
//!   its threshold exactly and one part in 2^20 of a step moves an output; their state column
//!   shows one part in 2^40);
//! - a snapshot taken mid-sequence and restored into a second engine, which then carries on;
//! - a checkpoint restored into the same engine three frames later, followed by six frames with
//!   other inputs;
//! - `halt`, `set_param` and `resume`, which re-seed the state and restart the clock, followed by
//!   a first frame at an earlier time than the last one.
//!
//! The sequence is run in Reference execution and again in Checked execution (the inputs are
//! finite, so no frame is refused), and both must give the recorded bits. `recording_claims`
//! checks that each recording could tell a wrong step from a right one.
//!
//! # Recording
//!
//! The files were recorded against the sources of the commit before the driver computed any
//! step, so they are that commit's bits and not this change's. To reproduce them, check out the
//! parent of the commit that added this file, add only this file, the `recording_claims` and
//! `state_words` modules beside it and the `mod previous_time_class_bits;` line of `facade.rs`, and run
//! `OCE_BLESS_PREVIOUS_TIME_CLASS_BITS=1 cargo nextest run -p oce-api --test facade -E
//! 'test(previous_time_class_bits)'`; the files come out byte-identical to the committed ones.
//! Regenerate on a later commit only when a change is meant to move a class's response, and
//! say in the PR which files moved and why.
//!
//! The files of `IntegratorWithReset`, `MovingAverage` and `TimerAccumulating` were recorded
//! again when those classes began to integrate the input held since the last frame (issue #1212):
//! their outputs changed, and the first two store that input in a state word of its own. Those of
//! `Derivative`, `LimitSlewRate` and `Ramp` were recorded again when those classes began to take
//! the exact response to their held inputs (issue #1213), which they store as well. The other
//! files still hold the original bits.
//!
//! The last three cases (`reals_derivative_floored`, `reals_limit_slew_rate_disabled` and
//! `reals_moving_average_coalescing`) were recorded later, on `development` at `707105d9`,
//! with the Reals classes still computing their step from their own word (issue #1232): the
//! same procedure, with that commit as the base.

use std::fmt::Write as _;
use std::path::PathBuf;

use oce_api::{Engine, ExecutionMode, Value};

mod recording_claims;
mod state_words;

const M: &str = "http://example.org#m";
const CDL: &str = "Buildings.Controls.OBC.CDL";

/// How a model input is driven.
#[derive(Clone, Copy)]
enum Drive {
    /// A Real in `[lo, hi]`, redrawn every frame.
    Real(f64, f64),
    /// A Real in `[lo, hi]`, redrawn every frame, scaled by the third value one frame in five.
    Excursion(f64, f64, f64),
    /// A Real in `[lo, hi]` that keeps each value for a drawn number of frames (`Run::dwell`).
    Held(f64, f64),
    /// A Boolean that keeps each value for a drawn number of frames (`Run::dwell`).
    Level,
    /// A Boolean that is true for single frames, one in seven: a reset or a trigger, rare
    /// enough that the state it clears builds up in between.
    Pulse,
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
/// A threshold just above a quarter of a second. The Boolean classes that accumulate steps run
/// on a clock of quarters (`on_quarters`), so their timers land on a threshold of whole quarters
/// exactly. Those classes compare with the dwell tolerance, `1e-9` of the duration
/// (`oce_blocks`' `dwell` module), so their outputs cannot show a smaller error of the step: a
/// step one part in 2^20 short leaves such a timer outside the tolerance and moves an output,
/// and a threshold `1e-7` above a whole quarter is outside the tolerance too and is reached
/// only by a step one part in 2^20 long. Each such case has both kinds. Their state column
/// (`state_words`) has no such limit: an accumulated time shows one part in 2^40 of a step.
const ABOVE_A_QUARTER: f64 = 0.250_000_1;
const ERROR: Drive = Drive::Real(-2.0, 2.0);
/// The controllers' limits and derivative filter. With `Nd = 1` a change of the error enters the
/// derivative term at its own size, not ten times it, so the term has weight without holding
/// the output on a limit.
const Y_MIN: (&str, &str, &str) = ("yMin", "double", "-1.0");
const Y_MAX: (&str, &str, &str) = ("yMax", "double", "1.0");
const ND: (&str, &str, &str) = ("Nd", "double", "1.0");
/// The controllers' inputs: an error within `0.45` in most frames, so the output stays between
/// the limits, and a setpoint excursion one frame in five that drives it onto one.
const SETPOINT: Drive = Drive::Excursion(-0.25, 0.25, 8.0);
const MEASURED: Drive = Drive::Real(-0.2, 0.2);

const CASES: &[Case] = &[
    Case {
        name: "logical_timer",
        class: "Logical.Timer",
        params: &[("t", "double", "0.3")],
        inputs: &[Drive::Level],
        outputs: &["Real", "Boolean"],
        retune: ("t", 0.2),
    },
    Case {
        name: "logical_timer_accumulating",
        class: "Logical.TimerAccumulating",
        params: &[("t", "double", "0.45")],
        inputs: &[Drive::Level, Drive::Pulse],
        outputs: &["Real", "Boolean"],
        retune: ("t", 0.4),
    },
    Case {
        name: "logical_true_delay",
        class: "Logical.TrueDelay",
        params: &[("delayTime", "double", "2.0000001")],
        inputs: &[Drive::Level],
        outputs: &["Boolean"],
        retune: ("delayTime", 0.5),
    },
    Case {
        name: "logical_true_false_hold",
        class: "Logical.TrueFalseHold",
        params: &[
            ("trueHoldDuration", "double", "0.5"),
            ("falseHoldDuration", "double", "0.2500001"),
        ],
        inputs: &[Drive::Level],
        outputs: &["Boolean"],
        retune: ("trueHoldDuration", ABOVE_A_QUARTER),
    },
    Case {
        name: "logical_true_hold_with_reset",
        class: "Logical.TrueHoldWithReset",
        params: &[("duration", "double", "0.5")],
        inputs: &[Drive::Level, Drive::Pulse],
        outputs: &["Boolean"],
        retune: ("duration", ABOVE_A_QUARTER),
    },
    Case {
        name: "logical_variable_pulse",
        class: "Logical.VariablePulse",
        params: &[
            ("period", "double", "2.0"),
            ("minTruFalHol", "double", "0.25"),
        ],
        inputs: &[Drive::Held(0.1, 0.9)],
        outputs: &["Boolean"],
        retune: ("period", 1.000_000_1),
    },
    Case {
        name: "logical_proof",
        class: "Logical.Proof",
        params: &[
            ("debounce", "double", "0.25"),
            ("feedbackDelay", "double", "0.5000001"),
        ],
        inputs: &[Drive::Level, Drive::Level],
        outputs: &["Boolean", "Boolean"],
        retune: ("feedbackDelay", 0.25),
    },
    Case {
        name: "integers_stage",
        class: "Integers.Stage",
        params: &[("n", "integer", "4"), ("holdDuration", "double", "0.5")],
        inputs: &[Drive::Held(0.0, 1.0)],
        outputs: &["Integer"],
        retune: ("holdDuration", 0.25),
    },
    Case {
        name: "reals_integrator_with_reset",
        class: "Reals.IntegratorWithReset",
        params: &[("k", "double", "0.7"), ("y_start", "double", "0.25")],
        inputs: &[ERROR, ERROR, Drive::Pulse],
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
        params: &[PI, ("Ti", "double", "0.8"), Y_MIN, Y_MAX],
        inputs: &[SETPOINT, MEASURED],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
    Case {
        name: "reals_pid_pd",
        class: "Reals.PID",
        params: &[PD, ("Td", "double", "0.2"), ND, Y_MIN, Y_MAX],
        inputs: &[SETPOINT, MEASURED],
        outputs: &["Real"],
        retune: ("Td", 0.12),
    },
    Case {
        name: "reals_pid_pid",
        class: "Reals.PID",
        params: &[
            PID,
            ("Ti", "double", "0.8"),
            ("Td", "double", "0.2"),
            ND,
            Y_MIN,
            Y_MAX,
        ],
        inputs: &[SETPOINT, MEASURED],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
    Case {
        name: "reals_pid_with_reset_pi",
        class: "Reals.PIDWithReset",
        params: &[PI, ("Ti", "double", "0.8"), Y_MIN, Y_MAX],
        inputs: &[SETPOINT, MEASURED, Drive::Pulse],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
    Case {
        name: "reals_pid_with_reset_pd",
        class: "Reals.PIDWithReset",
        params: &[PD, ("Td", "double", "0.2"), ND, Y_MIN, Y_MAX],
        inputs: &[SETPOINT, MEASURED, Drive::Pulse],
        outputs: &["Real"],
        retune: ("Td", 0.12),
    },
    Case {
        name: "reals_pid_with_reset_pid",
        class: "Reals.PIDWithReset",
        params: &[
            PID,
            ("Ti", "double", "0.8"),
            ("Td", "double", "0.2"),
            ND,
            Y_MIN,
            Y_MAX,
        ],
        inputs: &[SETPOINT, MEASURED, Drive::Pulse],
        outputs: &["Real"],
        retune: ("Ti", 0.5),
    },
    // Three branches the cases above do not take. A new case goes at the end: a case's place
    // in this list seeds its sequence.
    //
    // `T` at or below its floor about one frame in five, which sets the one-shot warning word.
    Case {
        name: "reals_derivative_floored",
        class: "Reals.Derivative",
        params: &[("y_start", "double", "0.1")],
        inputs: &[ERROR, Drive::Real(-0.4, 1.5), ERROR],
        outputs: &["Real"],
        retune: ("y_start", -0.2),
    },
    // Disabled, `u` passes through and is stored. The step plays no part in it, so this case
    // shows what is emitted and kept, and not a wrong step.
    Case {
        name: "reals_limit_slew_rate_disabled",
        class: "Reals.LimitSlewRate",
        params: &[
            ("raisingSlewRate", "double", "0.9"),
            ("fallingSlewRate", "double", "-0.6"),
            ("Td", "double", "0.3"),
            ("enable", "boolean", "false"),
        ],
        inputs: &[ERROR],
        outputs: &["Real"],
        retune: ("raisingSlewRate", 0.4),
    },
    // A window whose history resolution is 0.146 s, so frames closer than twice that coalesce
    // and set the block's coalesced word.
    Case {
        name: "reals_moving_average_coalescing",
        class: "Reals.MovingAverage",
        params: &[("delta", "double", "300.0")],
        inputs: &[ERROR],
        outputs: &["Real"],
        retune: ("delta", 1.2),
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
        Drive::Real(..) | Drive::Held(..) | Drive::Excursion(..) => "Real",
        Drive::Level | Drive::Pulse => "Boolean",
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

    /// The next frame's step on the clock of quarters: a repeated time one draw in four, a long
    /// step one in eight, otherwise a quarter or a half of a second.
    fn quarters(&mut self) -> f64 {
        match self.next() % 8 {
            0 | 1 => 0.0,
            2 => 0.5,
            3 => 1.75,
            4 | 5 => 0.25,
            _ => 0.25 * (1 + self.next() % 2) as f64,
        }
    }

    /// The next frame's step: a repeated time one draw in four, a long step one in eight,
    /// otherwise a fixed short step or an irregular one below half a second, so a hold or a
    /// delay of about a second spans several frames.
    fn step(&mut self) -> f64 {
        match self.next() % 8 {
            0 | 1 => 0.0,
            2 => 0.25,
            3 => 0.1,
            4 => 1.9,
            _ => 0.05 + 0.45 * self.unit(),
        }
    }
}

/// Whether the case runs on a clock of quarters of a second: the classes whose only outputs are
/// Boolean and whose state accumulates steps. Sums of quarters are exact, so their timers meet a
/// threshold exactly (`ABOVE_A_QUARTER`). The other cases take irregular steps.
fn on_quarters(case: &Case) -> bool {
    matches!(
        case.class,
        "Logical.TrueDelay"
            | "Logical.TrueFalseHold"
            | "Logical.TrueHoldWithReset"
            | "Logical.VariablePulse"
            | "Logical.Proof"
    )
}

struct Run<'a> {
    case: &'a Case,
    stream: Stream,
    levels: Vec<bool>,
    held: Vec<f64>,
    dwell: Vec<u8>,
    /// The factor on every drawn step: one for the recording.
    stretch: f64,
    time: f64,
    lines: String,
}

impl Run<'_> {
    /// Whether input `i` changes at this frame. A value stays for one, two, five or eight frames,
    /// drawn when it is set: the short stays end inside a class's hold or delay, and the long
    /// ones outlast it, so the output then changes on a frame whose inputs did not.
    fn dwell(&mut self, i: usize) -> bool {
        if self.dwell[i] > 0 {
            self.dwell[i] -= 1;
            return false;
        }
        self.dwell[i] = [0, 1, 4, 7][(self.stream.next() % 4) as usize];
        true
    }

    /// Draw the frame's inputs, execute it at the current time and record it under `phase`.
    fn frame(&mut self, engine: &mut Engine, phase: &str) {
        let names = ports(self.case);
        let mut inputs = Vec::new();
        for (i, drive) in self.case.inputs.iter().enumerate() {
            let value = match *drive {
                Drive::Real(lo, hi) => Value::Real(lo + (hi - lo) * self.stream.unit()),
                Drive::Excursion(lo, hi, scale) => {
                    let value = lo + (hi - lo) * self.stream.unit();
                    if self.stream.next().is_multiple_of(5) {
                        Value::Real(value * scale)
                    } else {
                        Value::Real(value)
                    }
                }
                Drive::Held(lo, hi) => {
                    if self.dwell(i) {
                        let value = lo + (hi - lo) * self.stream.unit();
                        self.held[i] = if on_quarters(self.case) {
                            (value * 8.0).round() / 8.0
                        } else {
                            value
                        };
                    }
                    Value::Real(self.held[i])
                }
                Drive::Pulse => Value::Boolean(self.stream.next().is_multiple_of(7)),
                Drive::Level => {
                    if self.dwell(i) {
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
        self.lines.push('\t');
        self.lines.push_str(&state_words::column(engine, self.case));
        self.lines.push('\n');
    }

    /// `count` frames, each after a drawn step.
    fn frames(&mut self, engine: &mut Engine, phase: &str, count: usize) {
        for _ in 0..count {
            let step = if on_quarters(self.case) {
                self.stream.quarters()
            } else {
                self.stream.step()
            };
            self.time += step * self.stretch;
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
    let _ = engine
        .load_cxf(text.as_bytes())
        .unwrap_or_else(|error| panic!("{} loads: {error:?}\n{text}", case.name));
    engine
}

/// The whole sequence of one case in one execution mode.
fn record(index: usize, case: &Case, mode: ExecutionMode) -> String {
    record_stretched(index, case, mode, 1.0)
}

/// [`record`] with every drawn step multiplied by `stretch`: the same inputs frame for frame,
/// on another clock.
fn record_stretched(index: usize, case: &Case, mode: ExecutionMode, stretch: f64) -> String {
    let mut run = Run {
        stretch,
        case,
        stream: Stream(0x1164_0000 + index as u64),
        // Inputs alternate their first level, so some are true at the first frame.
        levels: (0..case.inputs.len())
            .map(|input| (index + input).is_multiple_of(2))
            .collect(),
        held: vec![0.5; case.inputs.len()],
        dwell: vec![0; case.inputs.len()],
        // A first frame away from zero, negative for the odd cases.
        time: if index.is_multiple_of(2) { 3.5 } else { -7.25 },
        lines: String::new(),
    };
    let mut engine = loaded(case, mode);
    run.frame(&mut engine, "first");
    run.frames(&mut engine, "run", 16);

    // A snapshot mid-sequence continues in a second engine.
    let snapshot = engine.state_snapshot().expect("a snapshot");
    let mut engine = loaded(case, mode);
    engine
        .restore_state(&snapshot)
        .unwrap_or_else(|error| panic!("{} restores: {error:?}", case.name));
    run.frames(&mut engine, "restored", 12);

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
    let _ = engine.resume().expect("resumes");
    run.time -= 4.0;
    run.frame(&mut engine, "resumed-first");
    run.frames(&mut engine, "resumed", 16);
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
