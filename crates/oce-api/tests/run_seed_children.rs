//! The children of one run seed beside separately loaded engines, through the public facade.
//!
//! The children share the program their seed loaded (issue #1262). So each test runs several of
//! them interleaved, with parameters, inputs and a history of their own, and holds every child to
//! an engine that loaded the same document alone and was given the same calls.

use crate::frame_schedule::{input_value, time_at};
use crate::parameter_documents::{Shape, document, value};
use oce_api::{CompletedFrame, ContentId, Engine, ExecutionMode, OcError, RunMode, RunSeed, Value};
use oce_graph::BuildError;

const MODES: [ExecutionMode; 2] = [ExecutionMode::Reference, ExecutionMode::Checked];

/// A document and one of its Real parameters: the value the document gives it, and two edits that
/// each change an output within a [`STRETCH`] of frames.
struct Case {
    name: &'static str,
    bytes: &'static [u8],
    parameter: &'static str,
    authored: f64,
    edits: [f64; 2],
}

const CASES: [Case; 3] = [
    Case {
        name: "loop",
        bytes: include_bytes!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld"),
        parameter: "http://example.org#MinLoop.con.k",
        authored: 2.0,
        edits: [30.0, -1.25],
    },
    Case {
        name: "delay",
        bytes: include_bytes!("fixtures/frame_delay.jsonld"),
        parameter: "urn:frame:delay.samplePeriod",
        authored: 1.0,
        edits: [2.0, 400.0],
    },
    Case {
        name: "controller",
        bytes: include_bytes!("../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld"),
        parameter: "http://example.org#g36.source.cooling_only_controller.dam.conPID.k",
        authored: 0.5,
        edits: [0.25, 1.0],
    },
];

/// Frames each unit runs between two events of its history.
const STRETCH: u32 = 24;

fn load(bytes: &[u8], mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(bytes).unwrap();
    engine
}

fn seed(bytes: &[u8], mode: ExecutionMode) -> RunSeed {
    load(bytes, mode)
        .into_run_seed()
        .unwrap_or_else(|(_, error)| panic!("{error}"))
}

fn snapshot(engine: &Engine) -> Vec<u8> {
    engine.state_snapshot().unwrap().into_bytes()
}

/// Stage `value` and resume, which starts the run again whether or not the value is a new one.
fn edit(engine: &mut Engine, parameter: &str, value: f64) {
    engine.halt().unwrap();
    engine.set_param(parameter, Value::Real(value)).unwrap();
    let _ = engine.resume().unwrap();
}

/// Run one frame of the shared schedule, moved by `shift` frames of input and seconds of time.
fn tick(engine: &mut Engine, shift: u32, k: u32) -> CompletedFrame {
    let inputs: Vec<(String, Value)> = engine
        .input_definitions()
        .unwrap()
        .into_iter()
        .enumerate()
        .map(|(slot, d)| {
            let (min, max) = (d.min.as_ref(), d.max.as_ref());
            let value = input_value(d.value_type, min, max, slot, k + shift);
            (d.path, value)
        })
        .collect();
    let inputs: Vec<(&str, Value)> = inputs
        .iter()
        .map(|(path, value)| (path.as_str(), value.clone()))
        .collect();
    let plan = engine
        .prepare_frame(time_at(k) + f64::from(shift), &inputs)
        .unwrap();
    engine.execute_frame(plan).unwrap()
}

fn assert_same_frame(context: &str, child: &CompletedFrame, alone: &CompletedFrame) {
    assert_eq!(child.time().to_bits(), alone.time().to_bits(), "{context}");
    assert_eq!(child.sequence(), alone.sequence(), "{context}");
    for (left, right) in [
        (child.inputs(), alone.inputs()),
        (child.outputs(), alone.outputs()),
    ] {
        assert_eq!(left.len(), right.len(), "{context}");
        for ((path, x), (expected, y)) in left.iter().zip(right) {
            assert_eq!(path, expected, "{context}");
            assert!(x.bit_eq(y), "{context} {path}: {x:?} vs {y:?}");
        }
    }
    // Debug prints every field of a warning, its time with the shortest digits that round-trip.
    assert_eq!(
        format!("{:?}", child.diagnostics()),
        format!("{:?}", alone.diagnostics()),
        "{context}"
    );
}

/// A child of the seed and an engine that loaded the document alone, given the same calls.
struct Unit {
    context: String,
    child: Engine,
    alone: Engine,
    /// Moves this unit's inputs and clock away from its siblings'.
    shift: u32,
    /// The next frame of the shared schedule.
    next: u32,
}

impl Unit {
    fn new(context: String, seed: &RunSeed, alone: Engine, shift: u32) -> Self {
        Self {
            context,
            child: seed.fresh_engine().unwrap(),
            alone,
            shift,
            next: 0,
        }
    }

    fn both(&mut self, act: impl Fn(&mut Engine)) {
        act(&mut self.child);
        act(&mut self.alone);
        self.assert_same_engine();
    }

    /// Everything a host can read of the two engines: the identity, the parameters, the
    /// executable, and the state with every connector value.
    fn assert_same_engine(&self) {
        let (child, alone, context) = (&self.child, &self.alone, &self.context);
        assert_eq!(
            child.content_id().unwrap(),
            alone.content_id().unwrap(),
            "{context}"
        );
        assert_eq!(
            format!("{:?}", child.params().to_vec()),
            format!("{:?}", alone.params().to_vec()),
            "{context}"
        );
        assert_eq!(
            child.compile_blob().unwrap().bytes,
            alone.compile_blob().unwrap().bytes,
            "{context}"
        );
        assert_eq!(child.io().to_vec(), alone.io().to_vec(), "{context}");
        assert_eq!(child.topology(), alone.topology(), "{context}");
        assert!(snapshot(child) == snapshot(alone), "{context}: snapshots");
    }

    /// One frame on both engines, compared, and its outputs.
    fn frame(&mut self) -> Vec<Value> {
        let k = self.next;
        self.next += 1;
        let child = tick(&mut self.child, self.shift, k);
        let alone = tick(&mut self.alone, self.shift, k);
        assert_same_frame(&format!("{} frame {k}", self.context), &child, &alone);
        child.outputs().iter().map(|(_, v)| v.clone()).collect()
    }
}

/// Run every unit for a [`STRETCH`], one frame of each in turn. Returns each unit's outputs.
fn interleave(units: &mut [Unit]) -> Vec<Vec<Value>> {
    let mut outputs = vec![Vec::new(); units.len()];
    for _ in 0..STRETCH {
        for (unit, seen) in units.iter_mut().zip(&mut outputs) {
            seen.extend(unit.frame());
        }
    }
    for unit in units.iter() {
        unit.assert_same_engine();
    }
    outputs
}

fn differ(left: &[Value], right: &[Value]) -> bool {
    left.len() != right.len() || left.iter().zip(right).any(|(x, y)| !x.bit_eq(y))
}

#[test]
fn children_with_their_own_parameters_inputs_and_history_match_separately_loaded_engines() {
    for case in &CASES {
        for mode in MODES {
            let name = |unit: &str| format!("{} {mode:?} {unit}", case.name);
            let seed = seed(case.bytes, mode);
            let unit = |label, shift| Unit::new(name(label), &seed, load(case.bytes, mode), shift);
            // All but the third unit run the same inputs, so only the parameter tells them apart.
            let mut units = vec![
                unit("authored", 0),
                unit("edited", 0),
                unit("shifted", 5),
                unit("restarted", 0),
            ];
            for edited in [1, 3] {
                units[edited].both(|engine| edit(engine, case.parameter, case.edits[0]));
            }
            let outputs = interleave(&mut units);
            assert!(
                differ(&outputs[0], &outputs[1]),
                "{}",
                name("edit moved no output")
            );
            assert!(
                differ(&outputs[0], &outputs[2]),
                "{}",
                name("inputs moved no output")
            );

            // An edit in mid-run on one child, and a restart that keeps its parameters on two
            // others. The last unit has the second one's history but for the new value, so a
            // difference between them comes from the edit and not from the restart.
            units[1].both(|engine| edit(engine, case.parameter, case.edits[1]));
            units[2].both(|engine| edit(engine, case.parameter, case.authored));
            units[3].both(|engine| edit(engine, case.parameter, case.edits[0]));
            let outputs = interleave(&mut units);
            assert!(
                differ(&outputs[3], &outputs[1]),
                "{}",
                name("second edit moved no output")
            );

            // A new child continues a running sibling's snapshot beside it.
            let captured = units[0].child.state_snapshot().unwrap();
            let mut restored = unit("restored", 0);
            restored.both(|engine| engine.restore_state(&captured).unwrap());
            restored.next = units[0].next;
            units.push(restored);

            // The edited child rewinds to a checkpoint of its own while the others go on.
            // Nothing below needs the seed.
            let next = units[1].next;
            let checkpoint = units[1].child.checkpoint().unwrap();
            drop(seed);
            let first = interleave(&mut units);
            assert!(
                !differ(&first[0], &first[4]),
                "{}",
                name("restored child left its source")
            );
            units[1].both(|engine| engine.restore_checkpoint(&checkpoint).unwrap());
            units[1].next = next;
            let second = interleave(&mut units);
            assert!(
                !differ(&first[1], &second[1]),
                "{}",
                name("rewound child ran another course")
            );

            // Neither do the children need each other.
            while units.len() > 1 {
                units.remove(0);
                interleave(&mut units);
            }
        }
    }
}

/// The parameters, the identity, the executable's bytes and the run's state.
fn seen(engine: &Engine) -> (String, ContentId, Vec<u8>, Vec<u8>) {
    (
        format!("{:?}", engine.params().to_vec()),
        engine.content_id().unwrap(),
        engine.compile_blob().unwrap().bytes,
        snapshot(engine),
    )
}

/// A seed and one of its children in mid-run, which nothing done to another child may reach.
struct Bystanders {
    context: String,
    seed: RunSeed,
    sibling: Unit,
    running: (String, ContentId, Vec<u8>, Vec<u8>),
    fresh: (String, ContentId, Vec<u8>, Vec<u8>),
}

impl Bystanders {
    fn new(context: String, bytes: &[u8], mode: ExecutionMode) -> Self {
        let seed = seed(bytes, mode);
        let mut sibling = Unit::new(format!("{context} sibling"), &seed, load(bytes, mode), 0);
        for _ in 0..STRETCH {
            sibling.frame();
        }
        let running = seen(&sibling.child);
        let fresh = seen(&load(bytes, mode));
        let bystanders = Self {
            context,
            seed,
            sibling,
            running,
            fresh,
        };
        bystanders.assert_untouched("at first");
        bystanders
    }

    /// The sibling is as it was, and the seed still starts what a load alone gives.
    fn assert_untouched(&self, stage: &str) {
        let context = &self.context;
        let sibling = &self.sibling.child;
        assert!(seen(sibling) == self.running, "{context}, {stage}: sibling");
        let later = self.seed.fresh_engine().unwrap();
        assert!(seen(&later) == self.fresh, "{context}, {stage}: seed");
        for engine in [sibling, &later] {
            assert_eq!(engine.mode(), RunMode::Running, "{context}, {stage}");
        }
    }

    /// The sibling goes on beside the engine that loaded alone.
    fn assert_continues(mut self) {
        for _ in 0..STRETCH {
            self.sibling.frame();
        }
        self.sibling.assert_same_engine();
    }
}

#[test]
fn an_edit_on_one_child_reaches_neither_the_seed_nor_another_child() {
    for case in &CASES {
        for mode in MODES {
            let context = format!("{} {mode:?}", case.name);
            let others = Bystanders::new(context.clone(), case.bytes, mode);
            let mut edited = others.seed.fresh_engine().unwrap();
            for engine in [&edited, &others.sibling.child] {
                let value = engine.get_param(case.parameter).unwrap();
                assert!(value.bit_eq(&Value::Real(case.authored)), "{context}");
            }

            edited.halt().unwrap();
            let value = Value::Real(case.edits[0]);
            edited.set_param(case.parameter, value.clone()).unwrap();
            others.assert_untouched("staged");
            let _ = edited.resume().unwrap();
            others.assert_untouched("resumed");
            for k in 0..STRETCH {
                tick(&mut edited, 0, k);
            }
            others.assert_untouched("run");
            // A second edit writes into the graph the first one detached.
            edit(&mut edited, case.parameter, case.edits[1]);
            others.assert_untouched("edited again");
            // A reload gives the child a program of its own.
            let _ = edited.load_cxf(case.bytes).unwrap();
            edit(&mut edited, case.parameter, case.edits[0]);
            others.assert_untouched("reloaded");
            assert!(edited.get_param(case.parameter).unwrap().bit_eq(&value));
            assert_ne!(edited.content_id().unwrap(), others.fresh.1, "{context}");
            others.assert_continues();
        }
    }
}

/// A moving mean over `window` samples, which sizes the block's state.
fn moving_mean(window: &str) -> String {
    document(
        &Shape {
            class: "CDL.Discrete.TriggeredMovingMean",
            inputs: &[("u", "Real"), ("trigger", "Boolean")],
            output: ("y", "Real"),
        },
        &[value("n", window)],
        &[],
    )
}

fn assert_state_too_large<T>(context: &str, result: Result<T, OcError>) {
    match result {
        Err(OcError::Build {
            source: BuildError::StateTooLarge { .. },
            ..
        }) => (),
        Err(error) => panic!("{context}: expected StateTooLarge, got {error}"),
        Ok(_) => panic!("{context}: expected StateTooLarge"),
    }
}

#[test]
fn a_refused_load_or_resume_on_one_child_reaches_neither_the_seed_nor_another_child() {
    const WINDOW: &str = "http://example.org#S.blk.n";
    let bytes = moving_mean("4");
    // Two to the power of 23 samples: twice the state budget, which a load checks after it has
    // read the whole document and built its blocks and its schedule.
    let too_large = moving_mean("8388608");
    for mode in MODES {
        let context = format!("moving mean {mode:?}");
        let others = Bystanders::new(context.clone(), bytes.as_bytes(), mode);
        let mut refused = others.seed.fresh_engine().unwrap();
        for k in 0..STRETCH / 2 {
            tick(&mut refused, 3, k);
        }

        // A refused load leaves the child in its run too.
        let before = seen(&refused);
        assert!(refused.load_cxf(b"{").is_err(), "{context}");
        others.assert_untouched("an unreadable document");
        assert_state_too_large(&context, refused.load_cxf(too_large.as_bytes()));
        others.assert_untouched("a document past the state budget");
        assert!(seen(&refused) == before, "{context}: the child itself");

        // A refused resume has written its edit into the graph and taken it back.
        let authored = refused.get_param(WINDOW).unwrap();
        refused.halt().unwrap();
        refused.set_param(WINDOW, Value::Integer(1 << 23)).unwrap();
        assert_state_too_large(&context, refused.resume());
        assert_eq!(refused.mode(), RunMode::Halted, "{context}");
        others.assert_untouched("a refused resume");
        assert_state_too_large(&context, refused.resume());
        others.assert_untouched("a second refused resume");

        // With the authored value back, the child starts where its seed does.
        refused.set_param(WINDOW, authored).unwrap();
        let _ = refused.resume().unwrap();
        assert!(seen(&refused) == others.fresh, "{context}: corrected");
        others.assert_untouched("corrected");
        others.assert_continues();
    }
}
