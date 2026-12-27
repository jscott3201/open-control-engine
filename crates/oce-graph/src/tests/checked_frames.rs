//! Retry and publication at the checked blob boundary.

use std::sync::Mutex;

use super::*;
use crate::blob::{BlobInput, BlobSource, CheckedExecutable, Executable, encode};
use crate::frame::{
    Candidate, CheckedFrameError, FrameRefusal, NumericFault, NumericKind, NumericOrigin,
    NumericPass, NumericSite,
};
use oce_blocks::numeric::Expression;

#[test]
#[allow(
    clippy::print_stdout,
    reason = "report the measured host peak alongside the bound"
)]
fn a_full_word_arena_admits_the_candidate_on_top_of_the_live_state() {
    let window = i64::try_from(crate::MAX_STATE_WORDS).unwrap() - 4;
    let bytes = blob(&[(
        "CDL.Discrete.TriggeredMovingMean",
        &[("n", Value::Integer(window))],
    )]);
    let mut reference = None;
    let reference_heap = allocation_counter::measure(|| {
        reference = Some(Executable::from_blob(&bytes).unwrap());
    });
    let state = &reference.as_ref().unwrap().decoded().state;
    assert_eq!(
        (state.values.len(), state.words.len()),
        (3, crate::MAX_STATE_WORDS)
    );
    let arrays = size_of_val(state.values.as_slice()) + size_of_val(state.words.as_slice());
    let workspace = size_of_val(state.scratch.as_slice())
        + size_of_val(state.shadow_scratch.as_slice())
        + state.shadow_w.len()
        + state.shadow_s.len()
        + state.shadow_i.len();
    let mut checked = None;
    let checked_heap = allocation_counter::measure(|| {
        checked = Some(CheckedExecutable::from_blob(&bytes).unwrap());
    });
    let retained =
        u64::try_from(reference_heap.bytes_current).unwrap() + (arrays + workspace) as u64;
    assert_eq!(
        checked_heap.bytes_max,
        retained.max(reference_heap.bytes_max)
    );
    assert_eq!(checked_heap.bytes_current, retained as i64);
    println!(
        "full word arena: live {} bytes; candidate arrays {arrays} and workspace {workspace}; checked peak {} bytes",
        reference_heap.bytes_current, checked_heap.bytes_max
    );
    // The full 32-MiB copy and swap also fit their build-time reservation.
    let frame = allocation_counter::measure(|| {
        checked
            .as_mut()
            .unwrap()
            .execute_frame(
                0.0,
                &[Value::Real(2.0), Value::Boolean(true)],
                &NoopDiagnostics,
            )
            .unwrap();
    });
    assert_eq!(frame.count_total, 0);
}

/// Give every input its own boundary slot, in declaration order.
pub(super) fn blob(classes: &[(&str, &[(&str, Value)])]) -> Vec<u8> {
    let mut builder = ModelBuilder::default();
    for &(class, params) in classes {
        let (id, _, _) = builder.block_real(make(class, params));
        builder.model.blocks[id.0 as usize].params = param_table(params);
    }
    let schedule = compile(&builder.model, &builder.blocks).unwrap();
    let ports: Vec<_> = builder
        .model
        .blocks
        .iter()
        .flat_map(|b| &b.inputs)
        .collect();
    let paths: Vec<_> = (0..ports.len())
        .map(|i| format!("urn:test:input:{i:02}"))
        .collect();
    let inputs: Vec<_> = ports
        .into_iter()
        .zip(&paths)
        .map(|(&id, path)| BlobInput {
            path,
            value_type: builder.model.connectors[id.0 as usize].value_type,
            min: None,
            max: None,
            semantic_point: &[],
            targets: vec![id],
        })
        .collect();
    encode(&BlobSource {
        model: &builder.model,
        blocks: &builder.blocks,
        schedule: &schedule,
        content_id: None,
        inputs: &inputs,
        outputs: &[],
        frame_period: None,
    })
    .unwrap()
}

pub(super) fn same_frame(actual: &Executable<'_>, expected: &Executable<'_>) {
    assert_eq!(actual.sequence(), expected.sequence());
    assert_eq!(
        actual.time().map(f64::to_bits),
        expected.time().map(f64::to_bits)
    );
    same_run_state(&actual.decoded().state, &expected.decoded().state);
}

pub(super) fn same_run_state(actual: &RunState, expected: &RunState) {
    assert_eq!(actual.t.to_bits(), expected.t.to_bits());
    assert_eq!(actual.words, expected.words);
    assert_eq!(actual.shadow_i, expected.shadow_i);
    assert_eq!(actual.shadow_s, expected.shadow_s);
    assert_eq!(actual.shadow_w, expected.shadow_w);
    for (a, b) in [
        (&actual.values, &expected.values),
        (&actual.scratch, &expected.scratch),
        (&actual.shadow_scratch, &expected.shadow_scratch),
    ] {
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(b).all(|(x, y)| x.bit_eq(y)));
    }
}

#[test]
fn faults_in_either_pass_discard_writes_and_warnings_before_retry() {
    use Value::{Boolean, Real, String};
    // The update of a sample instant divides the step of the input by the period.
    let hold = &[("samplePeriod", Real(0.5))];
    let bytes = blob(&[
        (
            "CDL.Utilities.Assert",
            &[("message", String("first".into()))],
        ),
        (
            "CDL.Utilities.Assert",
            &[("message", String("second".into()))],
        ),
        ("CDL.Reals.Divide", &[]),
        ("CDL.Discrete.FirstOrderHold", hold),
        ("CDL.Discrete.FirstOrderHold", hold),
    ]);
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let diagnostics = CapturingDiagnostics::default();
    let oracle = CapturingDiagnostics::default();
    let good = [
        Boolean(false),
        Boolean(false),
        Real(-0.0),
        Real(1.0),
        Real(2.0),
        Real(1.0),
    ];
    for (slot, extreme, pass) in [
        (3, Real(0.0), NumericPass::Emit),
        (5, Real(f64::MAX), NumericPass::Update),
    ] {
        // Before the first acceptance too, a refused emission must preserve the seed.
        if pass == NumericPass::Update {
            assert_eq!(checked.execute_frame(0.0, &good, &diagnostics), Ok(1));
            reference.execute_frame(0.0, &good, &oracle).unwrap();
        }
        let mut bad = good.clone();
        bad[slot] = extreme;
        assert!(matches!(checked.execute_frame(2.0, &bad, &diagnostics),
            Err(CheckedFrameError::Numeric { source: NumericFault { origin: NumericOrigin::Block { pass: observed, .. }, .. } }) if observed == pass));
        assert_eq!(checked.candidate.discarded_warnings, (2, false));
        same_frame(&checked.live, &reference);
        assert_eq!(
            diagnostics.events.borrow().as_slice(),
            oracle.events.borrow().as_slice()
        );
    }
    assert_eq!(checked.execute_frame(2.0, &good, &diagnostics), Ok(2));
    reference.execute_frame(2.0, &good, &oracle).unwrap();
    same_frame(&checked.live, &reference);
    let events = diagnostics.events.borrow();
    assert_eq!(*events, *oracle.events.borrow());
    let messages: Vec<_> = events
        .iter()
        .map(|event| {
            assert_eq!(
                event.code,
                oce_blocks::RuntimeWarningCode::AssertConditionFalse
            );
            (
                event.block_index,
                event.message.as_str(),
                f64::from_bits(event.time_bits),
            )
        })
        .collect();
    assert_eq!(
        messages,
        [
            (0, "first", 0.0),
            (1, "second", 0.0),
            (0, "first", 2.0),
            (1, "second", 2.0)
        ]
    );
}

#[test]
fn repeated_warn_then_fault_reuses_the_warm_candidate_without_allocating() {
    use Value::{Boolean, Real};
    let bytes = blob(&[
        ("CDL.Utilities.Assert", &[]),
        ("CDL.Reals.Divide", &[]),
        ("CDL.Discrete.UnitDelay", &[]),
    ]);
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let sink = CapturingDiagnostics::default();
    let bad = [Boolean(false), Real(1.0), Real(0.0), Real(3.0)];
    let first = checked.execute_frame(2.0, &bad, &sink);
    assert!(matches!(first, Err(CheckedFrameError::Numeric { .. })));
    assert_eq!(checked.candidate.discarded_warnings, (1, false));
    let storm = allocation_counter::measure(|| {
        for _ in 0..512 {
            assert_eq!(checked.execute_frame(2.0, &bad, &sink), first);
            assert_eq!(checked.candidate.discarded_warnings, (1, false));
        }
    });
    assert_eq!((storm.count_total, storm.bytes_total), (0, 0));
    assert!(sink.events.borrow().is_empty());
    same_frame(&checked.live, &reference);
    let good = [Boolean(false), Real(1.0), Real(1.0), Real(3.0)];
    let oracle = CapturingDiagnostics::default();
    reference.execute_frame(2.0, &good, &oracle).unwrap();
    assert_eq!(checked.execute_frame(2.0, &good, &sink), Ok(1));
    assert_eq!(sink.events.borrow().len(), 1);
    assert_eq!(*sink.events.borrow(), *oracle.events.borrow());
    same_frame(&checked.live, &reference);
}

#[test]
fn exhausted_warning_storage_discards_earlier_warnings_and_allows_retry() {
    use Value::{Boolean, Real};
    let bytes = blob(&[
        ("CDL.Utilities.Assert", &[]),
        ("CDL.Utilities.Assert", &[]),
        ("CDL.Reals.Divide", &[]),
    ]);
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    checked.candidate.limit_warning_records(1);
    let sink = CapturingDiagnostics::default();
    let two = [Boolean(false), Boolean(false), Real(1.0), Real(1.0)];
    let mut bad = two.clone();
    bad[3] = Real(0.0);
    assert!(matches!(
        checked.execute_frame(2.0, &bad, &sink),
        Err(CheckedFrameError::Numeric { .. })
    ));
    assert_eq!(checked.candidate.discarded_warnings, (1, true));
    assert_eq!(
        checked.execute_frame(2.0, &two, &sink),
        Err(CheckedFrameError::WarningStorage)
    );
    assert_eq!(checked.candidate.discarded_warnings, (1, true));
    same_frame(&checked.live, &reference);
    assert!(sink.events.borrow().is_empty());
    let mut one = two;
    one[0] = Boolean(true);
    let oracle = CapturingDiagnostics::default();
    reference.execute_frame(2.0, &one, &oracle).unwrap();
    assert_eq!(checked.execute_frame(2.0, &one, &sink), Ok(1));
    assert_eq!(sink.events.borrow().len(), 1);
    assert_eq!(*sink.events.borrow(), *oracle.events.borrow());
    same_frame(&checked.live, &reference);
}

#[test]
fn a_custom_emitter_can_exhaust_records_or_text_but_a_numeric_fault_wins() {
    struct CustomEmitter(Box<dyn Block>);
    impl Block for CustomEmitter {
        fn signature(&self) -> &'static BlockSignature {
            self.0.signature()
        }
        fn kind(&self) -> BlockKind {
            BlockKind::Algebraic
        }
        fn feeds_through(&self, _: usize, _: usize) -> bool {
            false
        }
        fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], _: &mut dyn FnMut(usize, Value)) {
            if ctx.t() != 2.0 {
                return;
            }
            if matches!(inputs[0], Value::Boolean(true)) {
                // Enough text space, but only one record.
                ctx.warn(
                    "",
                    oce_blocks::RuntimeWarningCode::AssertConditionFalse,
                    "a",
                );
                ctx.warn(
                    "",
                    oce_blocks::RuntimeWarningCode::AssertConditionFalse,
                    "b",
                );
            } else {
                // One record with a message one byte longer than the declared maximum.
                ctx.warn(
                    self.signature().class_path,
                    oce_blocks::RuntimeWarningCode::AssertConditionFalse,
                    "ab",
                );
            }
        }
    }
    let bytes = blob(&[
        (
            "CDL.Utilities.Assert",
            &[("message", Value::String("a".into()))],
        ),
        ("CDL.Reals.Divide", &[]),
    ]);
    let mut decoded = crate::blob::decode(&bytes).unwrap();
    decoded.blocks[0] = Box::new(CustomEmitter(make("CDL.Utilities.Assert", &[])));
    let mut checked = CheckedExecutable::from_decoded(decoded).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let sink = CapturingDiagnostics::default();
    for records in [true, false] {
        let mut inputs = [Value::Boolean(records), Value::Real(1.0), Value::Real(1.0)];
        assert_eq!(
            checked.execute_frame(2.0, &inputs, &sink),
            Err(CheckedFrameError::WarningStorage)
        );
        inputs[2] = Value::Real(0.0);
        assert!(matches!(
            checked.execute_frame(2.0, &inputs, &sink),
            Err(CheckedFrameError::Numeric { .. })
        ));
        assert_eq!(
            checked.candidate.discarded_warnings,
            (usize::from(records), true)
        );
        same_frame(&checked.live, &reference);
        assert!(sink.events.borrow().is_empty());
    }
    let good = [Value::Boolean(true), Value::Real(1.0), Value::Real(1.0)];
    assert_eq!(checked.execute_frame(3.0, &good, &sink), Ok(1));
    reference.execute_frame(3.0, &good, &sink).unwrap();
    same_frame(&checked.live, &reference);
    assert!(sink.events.borrow().is_empty());
}

#[test]
fn unwinding_during_publication_never_replays_a_warning() {
    use crate::blob::{CheckedStateWordsError, StateWordsRefusal};

    struct Interrupt;
    impl Diagnostics for Interrupt {
        fn warn(&self, _: &str, _: u32, _: oce_blocks::RuntimeWarningCode, _: &str, _: f64) {
            panic!("host callback interrupted");
        }
    }
    let bytes = blob(&[("CDL.Utilities.Assert", &[])]);
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let inputs = [Value::Boolean(false)];
    let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        checked.execute_frame(1.0, &inputs, &Interrupt)
    }));
    assert!(unwind.is_err());
    assert_eq!(checked.live.sequence(), 1); // committed before publication
    assert_eq!(
        checked.execute_frame(f64::NAN, &inputs, &Interrupt),
        Err(CheckedFrameError::Admission {
            source: FrameRefusal::FrameTainted
        })
    );
    // The blob only restores words, which cannot clear taint. A fresh checked decode
    // installs a new live image and the workspace reserved for that image.
    assert_eq!(
        checked.restore_state_words(&[]),
        Err(CheckedStateWordsError::Structural {
            source: StateWordsRefusal::FrameTainted
        })
    );
    checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let mut reference = Executable::from_blob(&bytes).unwrap();
    let sink = CapturingDiagnostics::default();
    let silent = [Value::Boolean(true)];
    assert_eq!(checked.execute_frame(3.0, &silent, &sink), Ok(1));
    reference
        .execute_frame(3.0, &silent, &NoopDiagnostics)
        .unwrap();
    assert!(sink.events.borrow().is_empty());
    same_frame(&checked.live, &reference);
}

#[test]
fn restored_checkpoint_span_overflow_is_reported_in_the_same_emission() {
    let time = f64::MAX / 4.0;
    let bytes = blob(&[("CDL.Reals.MovingAverage", &[("delta", Value::Real(time))])]);
    let mut checked = CheckedExecutable::from_blob(&bytes).unwrap();
    let inputs = [Value::Real(0.0)];
    checked
        .execute_frame(time, &inputs, &NoopDiagnostics)
        .unwrap();
    let mut words = checked.live.state_words().to_vec();
    words[1] = (-f64::MAX).to_bits(); // finite t_start
    words[3] = 2;
    words[6] = words[1];
    words[7] = time.to_bits();
    // target = time - delta = 0: numerator finite, denominator infinite.
    checked.restore_state_words(&words).unwrap();
    assert!(
        matches!(checked.execute_frame(time, &inputs, &NoopDiagnostics),
        Err(CheckedFrameError::Numeric { source: NumericFault { origin: NumericOrigin::Block { pass: NumericPass::Emit, site: NumericSite::Expression(site), .. }, .. } }) if site == Expression::ElapsedWindows.into())
    );
    assert_eq!(checked.live.state_words(), words);
    assert_eq!(checked.live.sequence(), 1);
}

/// The pass and the block that raise a fault, when one is to.
type Armed = Arc<Mutex<Option<(NumericPass, usize)>>>;

/// `[interval, held]` in the first two words of its region. Every pass that may write its state
/// does so, warns with the pass's name, and then observes an infinity when it is the armed firing,
/// so a refusal has something to discard.
struct FaultingPass {
    signature: &'static BlockSignature,
    index: usize,
    armed: Armed,
    log: Arc<Mutex<Vec<(NumericPass, usize)>>>,
}

impl FaultingPass {
    fn fire(&self, pass: NumericPass, ctx: &Ctx<'_>) {
        self.log.lock().unwrap().push((pass, self.index));
        let (_, name) = PASSES.into_iter().find(|(p, _)| *p == pass).unwrap();
        ctx.warn(
            "",
            oce_blocks::RuntimeWarningCode::AssertConditionFalse,
            name,
        );
        if *self.armed.lock().unwrap() == Some((pass, self.index)) {
            // Only a library class can observe through a context, so let one store the infinity:
            // on a fresh region `TriggeredMax` stores its input in word 0.
            make("CDL.Discrete.TriggeredMax", &[]).update_state(
                ctx,
                &[Value::Real(f64::INFINITY), Value::Boolean(false)],
                &mut [0; 3],
            );
        }
    }
}

impl Block for FaultingPass {
    fn signature(&self) -> &'static BlockSignature {
        self.signature
    }
    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }
    fn feeds_through(&self, _: usize, _: usize) -> bool {
        false
    }
    fn state_len(&self) -> usize {
        2
    }
    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        let [interval, held] = [region[0], region[1]].map(f64::from_bits);
        region[0] = (interval + held * ctx.step()).to_bits();
        self.fire(NumericPass::Advance, ctx);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        _: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        emit(0, Value::Real(f64::from_bits(region[0])));
        self.fire(NumericPass::Emit, ctx);
    }
    fn update_state(&self, ctx: &Ctx<'_>, _: &[Value], region: &mut [u64]) {
        region[0] = (f64::from_bits(region[0]) + 1.0).to_bits();
        self.fire(NumericPass::Update, ctx);
    }
    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        let Value::Real(u) = inputs[0] else {
            panic!("a Real input, got {:?}", inputs[0]);
        };
        region[1] = u.to_bits();
        self.fire(NumericPass::Commit, ctx);
    }
}

/// The passes of one frame in order, each with the word the receipt's text names it by.
const PASSES: [(NumericPass, &str); 4] = [
    (NumericPass::Advance, "advance"),
    (NumericPass::Emit, "emit"),
    (NumericPass::Update, "update"),
    (NumericPass::Commit, "commit"),
];

type FaultingRig<'a> = (
    CheckedExecutable<'a>,
    Executable<'a>,
    Armed,
    Arc<Mutex<Vec<(NumericPass, usize)>>>,
);

/// Two [`FaultingPass`] blocks in checked execution, and the same two never armed in reference
/// execution, with the switch and the log of the checked pair.
fn faulting_rig(bytes: &[u8]) -> FaultingRig<'_> {
    let decoded = |armed: &Armed, log: &Arc<Mutex<Vec<_>>>| {
        let mut decoded = crate::blob::decode(bytes).unwrap();
        for (index, block) in decoded.blocks.iter_mut().enumerate() {
            *block = Box::new(FaultingPass {
                signature: block.signature(),
                index,
                armed: Arc::clone(armed),
                log: Arc::clone(log),
            });
        }
        decoded
    };
    let (armed, log) = (Arc::default(), Arc::default());
    let mut checked = CheckedExecutable::from_decoded(decoded(&armed, &log)).unwrap();
    // Two blocks warn in each of four passes, with the pass's name.
    checked.candidate = Candidate::for_test_emitter(&checked.live.decoded().state, 8, 64);
    let reference = Executable::from_decoded(decoded(&Arc::default(), &Arc::default()));
    (checked, reference, armed, log)
}

fn faulting_blob() -> Vec<u8> {
    blob(&[
        ("CDL.Reals.IntegratorWithReset", &[]),
        ("CDL.Reals.IntegratorWithReset", &[]),
    ])
}

/// `u` for block 0 and ten times it for block 1, so that neither can pass for the other.
fn faulting_inputs(u: f64) -> [Value; 6] {
    let [reset, trigger] = [Value::Real(0.0), Value::Boolean(false)];
    [
        Value::Real(u),
        reset.clone(),
        trigger.clone(),
        Value::Real(10.0 * u),
        reset,
        trigger,
    ]
}

/// Absolute values, where the other tests compare with a run of the same evaluator: whose words
/// each firing writes, and whose index its warning carries.
#[test]
fn every_pass_fires_each_block_on_its_own_words_and_under_its_own_index() {
    let bytes = faulting_blob();
    let (mut checked, mut reference, _, _) = faulting_rig(&bytes);
    let sinks = [(); 2].map(|()| CapturingDiagnostics::default());
    for (time, u) in [(0.0, 3.0), (2.0, 5.0)] {
        let inputs = faulting_inputs(u);
        checked.execute_frame(time, &inputs, &sinks[0]).unwrap();
        reference.execute_frame(time, &inputs, &sinks[1]).unwrap();
    }
    // Frame 0 updates 0 to 1 and holds 3 (30). Frame 2 advances by 2 * 3 to 7 (2 * 30, to 61),
    // emits that, updates it by 1 and holds 5 (50).
    for live in [&checked.live, &reference] {
        let decoded = live.decoded();
        for (block, y, want) in [(0, 7.0, [8.0, 5.0]), (1, 61.0, [62.0, 50.0])] {
            let slot = decoded.state.slots[decoded.state.slot_of[block]];
            let words = &decoded.state.words[slot.offset..slot.offset + 2];
            assert_eq!(words, want.map(f64::to_bits), "block {block}");
            let output = decoded.model.blocks[block].outputs[0];
            assert!(decoded.state.values[output.0 as usize].bit_eq(&Value::Real(y)));
        }
    }
    let want: Vec<_> = [(0.0, &PASSES[1..]), (2.0, &PASSES[..])]
        .into_iter()
        .flat_map(|(time, passes)| {
            passes
                .iter()
                .flat_map(move |&(_, name)| [(name, 0, time), (name, 1, time)])
        })
        .collect();
    for sink in &sinks {
        let events = sink.events.borrow();
        let got: Vec<_> = events
            .iter()
            .map(|event| {
                let time = f64::from_bits(event.time_bits);
                (event.message.as_str(), event.block_index, time)
            })
            .collect();
        assert_eq!(got, want);
    }
}

#[test]
fn a_fault_in_any_pass_keeps_nothing_of_the_frame_and_names_the_pass() {
    let bytes = faulting_blob();
    for (position, (pass, name)) in PASSES.into_iter().enumerate() {
        // On the first frame, which has no advance to refuse, and on a later one; in each block.
        for (accepted, faulting) in [(0, 0), (0, 1), (2, 0), (2, 1)] {
            if accepted == 0 && pass == NumericPass::Advance {
                continue;
            }
            let (mut checked, mut reference, armed, log) = faulting_rig(&bytes);
            let (sink, oracle) = (
                CapturingDiagnostics::default(),
                CapturingDiagnostics::default(),
            );
            for frame in 0..accepted {
                let (time, inputs) = (f64::from(frame), faulting_inputs(3.0));
                checked.execute_frame(time, &inputs, &sink).unwrap();
                reference.execute_frame(time, &inputs, &oracle).unwrap();
            }
            same_frame(&checked.live, &reference);

            *armed.lock().unwrap() = Some((pass, faulting));
            log.lock().unwrap().clear();
            let inputs = faulting_inputs(5.0);
            let error = checked.execute_frame(4.0, &inputs, &sink).unwrap_err();
            let CheckedFrameError::Numeric { source: fault } = error else {
                panic!("a numeric fault, got {error:?}");
            };
            assert_eq!(
                fault,
                NumericFault {
                    kind: NumericKind::PositiveInfinity,
                    origin: NumericOrigin::Block {
                        index: u32::try_from(faulting).unwrap(),
                        class: "CDL.Reals.IntegratorWithReset",
                        pass,
                        site: NumericSite::InternalWord(0),
                    },
                }
            );
            assert_eq!(
                fault.to_string(),
                format!(
                    "positive infinity in CDL.Reals.IntegratorWithReset (block {faulting}), {name}, \
                     internal word 0"
                )
            );
            // Every earlier pass ran on both blocks; the faulting one stopped at the fault.
            let skipped = usize::from(accepted == 0);
            let mut ran: Vec<_> = PASSES[skipped..position]
                .iter()
                .flat_map(|&(earlier, _)| [(earlier, 0), (earlier, 1)])
                .collect();
            ran.extend((0..=faulting).map(|block| (pass, block)));
            assert_eq!(*log.lock().unwrap(), ran);
            assert_eq!(checked.candidate.discarded_warnings, (ran.len(), false));
            same_frame(&checked.live, &reference);
            assert_eq!(*sink.events.borrow(), *oracle.events.borrow());

            // The same frame is accepted once nothing faults, from the state before the refusal.
            *armed.lock().unwrap() = None;
            checked.execute_frame(4.0, &inputs, &sink).unwrap();
            reference.execute_frame(4.0, &inputs, &oracle).unwrap();
            same_frame(&checked.live, &reference);
            assert_eq!(*sink.events.borrow(), *oracle.events.borrow());
        }
    }
}

#[test]
fn a_skipped_advance_cannot_refuse_the_frame() {
    let bytes = faulting_blob();
    let (mut checked, _, armed, log) = faulting_rig(&bytes);
    *armed.lock().unwrap() = Some((NumericPass::Advance, 0));
    let inputs = faulting_inputs(1.0);
    // The first frame, a repeated time, and a step of `-0.0`.
    for (sequence, time) in (1..).zip([0.0, 0.0, -0.0]) {
        assert_eq!(
            checked.execute_frame(time, &inputs, &NoopDiagnostics),
            Ok(sequence)
        );
    }
    let mut log = log.lock().unwrap();
    assert!(!log.is_empty());
    assert!(log.drain(..).all(|(pass, _)| pass != NumericPass::Advance));
    drop(log);
    let refused = checked.execute_frame(1.0, &inputs, &NoopDiagnostics);
    assert!(matches!(refused, Err(CheckedFrameError::Numeric { .. })));
}
