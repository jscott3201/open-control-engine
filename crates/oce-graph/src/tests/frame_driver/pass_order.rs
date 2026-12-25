//! The four passes of a frame: their order over the whole schedule, when the advance is skipped,
//! and what each pass finds in a block's state and inputs.
//!
//! A test block stands in for the continuous classes of `docs/design/block-wise-hold.md`, so that
//! each firing can be recorded; `checked_held_inputs.rs` covers the registry's own. A refusal raised in each pass is
//! covered in `checked_frames.rs`, and the context each pass receives in `driver_clock.rs`.

use std::sync::Mutex;

use super::*;
use crate::frame::Candidate;

/// One firing: the pass, the block's tag, and the inputs the pass received (none in the advance).
type Firing = (&'static str, usize, Vec<Value>);
type Log = Arc<Mutex<Vec<Firing>>>;

/// Word 0: the interval state, the integral of the held input. Word 1: the held input.
const INTERVAL: usize = 0;
const HELD: usize = 1;

/// A stateful block that integrates its first input over the time between frames, as a class with
/// a held word does, and records every firing.
struct HeldIntegral {
    tag: usize,
    log: Log,
    signature: &'static BlockSignature,
    feedthrough: bool,
    settled: &'static [usize],
}

static REAL_INPUT: BlockSignature = BlockSignature::new(
    "test.HeldIntegral",
    &[PortKind::Real],
    &[PortKind::Real],
    true,
);
static BOOLEAN_INPUT: BlockSignature = BlockSignature::new(
    "test.HeldIntegral",
    &[PortKind::Boolean],
    &[PortKind::Real],
    true,
);

impl HeldIntegral {
    fn new(tag: usize, log: &Log) -> Self {
        Self {
            tag,
            log: Arc::clone(log),
            signature: &REAL_INPUT,
            feedthrough: false,
            settled: &[],
        }
    }

    fn record(&self, pass: &'static str, inputs: &[Value]) {
        let firing = (pass, self.tag, inputs.to_vec());
        self.log.lock().unwrap().push(firing);
    }
}

impl Block for HeldIntegral {
    fn signature(&self) -> &'static BlockSignature {
        self.signature
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }
    fn feeds_through(&self, _: usize, _: usize) -> bool {
        self.feedthrough
    }
    fn settled_event_inputs(&self) -> &[usize] {
        self.settled
    }
    fn state_len(&self) -> usize {
        2
    }
    /// A `-0.0` interval state, which adding any zero increment but `-0.0` turns into `+0.0`.
    fn init_state(&self, region: &mut [u64], _: &ParamTable) {
        region[INTERVAL] = (-0.0_f64).to_bits();
        region[HELD] = 0.0_f64.to_bits();
    }
    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        self.record("advance", &[]);
        let increment = f64::from_bits(region[HELD]) * ctx.step();
        region[INTERVAL] = (f64::from_bits(region[INTERVAL]) + increment).to_bits();
    }
    fn emit_from_state(
        &self,
        _: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        self.record("emit", inputs);
        emit(0, real(f64::from_bits(region[INTERVAL])));
    }
    fn update_state(&self, _: &Ctx<'_>, inputs: &[Value], _: &mut [u64]) {
        self.record("update", inputs);
    }
    fn commit_state(&self, _: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        self.record("commit", inputs);
        if let Value::Real(u) = inputs[0] {
            region[HELD] = u.to_bits();
        }
    }
}

/// Test blocks on hand-wired connections, run by either driver.
struct Bench {
    builder: ModelBuilder,
    schedule: Schedule,
    state: RunState,
    prev_t: Option<f64>,
    sequence: u64,
    tainted: bool,
    candidate: Option<Candidate>,
    /// The one boundary input, when the bench has one.
    slots: Vec<(Vec<ConnectorId>, Option<Value>, Option<Value>)>,
}

impl Bench {
    fn new(builder: ModelBuilder, input: Option<ConnectorId>, checked: bool) -> Self {
        let schedule = compile(&builder.model, &builder.blocks).unwrap();
        let state = allocate_state(&builder.model, &builder.blocks).unwrap();
        Self {
            candidate: checked.then(|| Candidate::for_test_emitter(&state, 0, 0)),
            schedule,
            state,
            builder,
            prev_t: None,
            sequence: 0,
            tainted: false,
            slots: input
                .map(|port| (vec![port], None, None))
                .into_iter()
                .collect(),
        }
    }

    fn frame(&mut self, time: f64, values: &[Value]) {
        let mut driver = FrameDriver {
            model: &self.builder.model,
            schedule: &self.schedule,
            blocks: &self.builder.blocks,
            state: &mut self.state,
            prev_t: &mut self.prev_t,
            sequence: &mut self.sequence,
            tainted: &mut self.tainted,
            skipped: 0.0,
        };
        let frame = Frame {
            slots: &self.slots,
            values,
        };
        match &mut self.candidate {
            Some(candidate) => {
                candidate
                    .execute(&mut driver, time, &frame, ADMIT, &NoopDiagnostics)
                    .unwrap();
            }
            None => {
                driver
                    .execute(time, &frame, ADMIT, &NoopDiagnostics)
                    .unwrap();
            }
        }
    }
}

/// One integral with its input on the boundary, and its output connector.
fn single(checked: bool) -> (Bench, ConnectorId, Log) {
    let log = Log::default();
    let mut b = ModelBuilder::default();
    let (_, inputs, outputs) = b.block_real(Box::new(HeldIntegral::new(0, &log)));
    (Bench::new(b, Some(inputs[0]), checked), outputs[0], log)
}

fn passes(log: &Log) -> Vec<(&'static str, usize)> {
    let mut log = log.lock().unwrap();
    log.drain(..).map(|(pass, tag, _)| (pass, tag)).collect()
}

#[test]
fn each_pass_runs_over_the_whole_schedule_before_the_next() {
    for checked in [false, true] {
        let log = Log::default();
        let mut b = ModelBuilder::default();
        let mut blocks = [0, 1].map(|tag| {
            let mut block = HeldIntegral::new(tag, &log);
            block.feedthrough = true;
            b.block_real(Box::new(block))
        });
        // Block 1 drives block 0, so the schedule is not the declaration order.
        let (_, first_in, _) = &mut blocks[0];
        let sink = first_in[0];
        let (_, second_in, second_out) = &blocks[1];
        b.connect(second_out[0], sink);
        let mut bench = Bench::new(b, Some(second_in[0]), checked);
        assert_eq!(bench.schedule.order, [BlockId(1), BlockId(0)]);

        bench.frame(1.0, &[real(2.0)]);
        let without_advance = [
            ("emit", 1),
            ("emit", 0),
            ("update", 1),
            ("update", 0),
            ("commit", 1),
            ("commit", 0),
        ];
        assert_eq!(passes(&log), without_advance);
        bench.frame(3.0, &[real(2.0)]);
        let mut all = vec![("advance", 1), ("advance", 0)];
        all.extend(without_advance);
        assert_eq!(passes(&log), all);
        // A repeated time skips the advance again, and only the advance.
        bench.frame(3.0, &[real(2.0)]);
        assert_eq!(passes(&log), without_advance);

        // Each block advanced and committed its own words from its own input. Block 1 held 2 over
        // (1, 3] and (3, 4], so its state is 2 * 2 + 2 * 1 = 6, and it now holds the boundary's 7.
        // Block 0 held block 1's output: its first, -0, over (1, 3], then the 4 of time 3 over
        // (3, 4], so its state is 4 * 1 = 4, and it now holds the 6 block 1 emits at time 4.
        bench.frame(4.0, &[real(7.0)]);
        let region = |block: usize| {
            let slot = bench.state.slots[bench.state.slot_of[block]];
            [INTERVAL, HELD].map(|word| f64::from_bits(bench.state.words[slot.offset + word]))
        };
        assert_eq!(region(1), [6.0, 7.0]);
        assert_eq!(region(0), [4.0, 6.0]);
    }
}

/// The advance applies the value the previous frame committed over the step, the emit sees the
/// advanced state, and at a repeated time the last committed value is the one held.
#[test]
fn a_frame_shows_the_response_to_the_value_held_since_the_previous_one() {
    for checked in [false, true] {
        let (mut bench, y, _) = single(checked);
        for (time, u, want) in [
            (0.0, 2.0, -0.0),
            (0.5, 3.0, 1.0),
            (2.0, 5.0, 5.5),
            (2.0, 7.0, 5.5),
            (3.0, 0.0, 12.5),
        ] {
            bench.frame(time, &[real(u)]);
            let got = &bench.state.values[y.0 as usize];
            assert!(got.bit_eq(&real(want)), "at {time}: {got:?}, want {want}");
            assert_eq!(bench.state.words[HELD], f64::to_bits(u));
        }
    }
}

#[test]
fn a_skipped_advance_keeps_the_bits_of_every_interval_word() {
    for checked in [false, true] {
        let (mut bench, _, log) = single(checked);
        // The first frame, a repeated time, and `-0.0` after `+0.0`, whose step is `-0.0`.
        for time in [0.0, 0.0, -0.0, 0.0] {
            bench.frame(time, &[real(0.0)]);
            assert_eq!(bench.state.words[INTERVAL], (-0.0_f64).to_bits());
            assert_eq!(passes(&log), [("emit", 0), ("update", 0), ("commit", 0)]);
        }
        // The next step runs the advance, whose zero increment does change the sign.
        bench.frame(1.0, &[real(0.0)]);
        assert_eq!(bench.state.words[INTERVAL], 0.0_f64.to_bits());
    }
}

/// The two skips are separate conditions. A driver's initial frame always has a zero step, so the
/// raw entry shows that the flag alone skips the advance, and that a step alone runs it.
#[test]
fn the_initial_flag_skips_the_advance_whatever_the_step_is() {
    let (mut bench, _, log) = single(false);
    for (initial, step, advances) in [
        (true, 5.0, false),
        (false, 0.0, false),
        (false, -0.0, false),
        (false, f64::MIN_POSITIVE, true),
        (false, 5.0, true),
    ] {
        let mut ctx = EvalContext {
            model: &bench.builder.model,
            schedule: &bench.schedule,
            blocks: &bench.builder.blocks,
            diagnostics: &NoopDiagnostics,
            state: &mut bench.state,
            initial,
            step,
            skipped: 0.0,
        };
        eval_tick(&mut ctx, 5.0);
        assert_eq!(
            passes(&log).contains(&("advance", 0)),
            advances,
            "initial {initial}, step {step}"
        );
    }
}

/// The commit receives what the update did, the settled-value pair and the initial frame's
/// substituted value included.
#[test]
fn the_commit_receives_the_inputs_the_update_received() {
    let boolean = Value::Boolean;
    for checked in [false, true] {
        let log = Log::default();
        let mut b = ModelBuilder::default();
        let (_, _, sample) = b.block_real(make(
            "CDL.Logical.Sources.SampleTrigger",
            &[("period", real(2.0))],
        ));
        let mut block = HeldIntegral::new(0, &log);
        block.signature = &BOOLEAN_INPUT;
        block.feedthrough = true;
        block.settled = &[0];
        let (_, inputs, _) = b.block_real(Box::new(block));
        b.connect(sample[0], inputs[0]);
        let mut bench = Bench::new(b, None, checked);
        for (time, want) in [
            // The sample fires at frame 0, where a settled input reads its value at initialisation.
            (0.0, [false, false, true]),
            (1.0, [false, false, false]),
            (2.0, [true, false, true]),
        ] {
            bench.frame(time, &[]);
            let received: Vec<_> = log
                .lock()
                .unwrap()
                .drain(..)
                .filter(|(pass, ..)| matches!(*pass, "update" | "commit"))
                .collect();
            assert_eq!(received.len(), 2);
            for ((pass, _, inputs), name) in received.iter().zip(["update", "commit"]) {
                assert_eq!(*pass, name);
                assert_eq!(inputs.len(), want.len());
                assert!(
                    inputs
                        .iter()
                        .zip(want)
                        .all(|(value, want)| value.bit_eq(&boolean(want))),
                    "{pass} at {time}: {inputs:?}, want {want:?}"
                );
            }
        }
    }
}
