//! Retry and publication at the checked blob boundary.

use super::*;
use crate::blob::{BlobInput, BlobSource, CheckedExecutable, Executable, encode};
use crate::frame::{
    CheckedFrameError, FrameRefusal, NumericFault, NumericOrigin, NumericPass, NumericSite,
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
fn blob(classes: &[(&str, &[(&str, Value)])]) -> Vec<u8> {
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
        ("CDL.Reals.IntegratorWithReset", &[]),
        ("CDL.Reals.IntegratorWithReset", &[]),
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
        Real(0.0),
        Boolean(false),
        Real(1.0),
        Real(0.0),
        Boolean(false),
    ];
    for (slot, extreme, pass) in [
        (3, Real(0.0), NumericPass::Emit),
        (7, Real(f64::MAX), NumericPass::Update),
    ] {
        // Before the first acceptance too, a refused emission must preserve the seed.
        if pass == NumericPass::Update {
            assert_eq!(checked.execute_frame(0.0, &good, &diagnostics), Ok(1));
            reference.execute_frame(0.0, &good, &oracle).unwrap();
        }
        let mut bad = good.clone();
        bad[slot] = extreme;
        assert!(matches!(checked.execute_frame(2.0, &bad, &diagnostics),
            Err(CheckedFrameError::Numeric(NumericFault { origin: NumericOrigin::Block { pass: observed, .. }, .. })) if observed == pass));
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
    assert!(matches!(first, Err(CheckedFrameError::Numeric(_))));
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
        Err(CheckedFrameError::Numeric(_))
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
            Err(CheckedFrameError::Numeric(_))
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
        Err(CheckedFrameError::Admission(FrameRefusal::FrameTainted))
    );
    // The blob only restores words, which cannot clear taint. A fresh checked decode
    // installs a new live image and the workspace reserved for that image.
    assert_eq!(
        checked.restore_state_words(&[]),
        Err(CheckedStateWordsError::Structural(
            StateWordsRefusal::FrameTainted
        ))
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
    words[4] = 2;
    words[6] = words[1];
    words[7] = time.to_bits();
    // target = time - delta = 0: numerator finite, denominator infinite.
    checked.restore_state_words(&words).unwrap();
    assert!(
        matches!(checked.execute_frame(time, &inputs, &NoopDiagnostics),
        Err(CheckedFrameError::Numeric(NumericFault { origin: NumericOrigin::Block { pass: NumericPass::Emit, site: NumericSite::Expression(site), .. }, .. })) if site == Expression::ElapsedWindows.into())
    );
    assert_eq!(checked.live.state_words(), words);
    assert_eq!(checked.live.sequence(), 1);
}
