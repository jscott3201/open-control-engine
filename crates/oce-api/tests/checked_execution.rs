//! The public load, frame, rebuild and continuation contracts of checked execution.

use oce_api::{
    CheckedLoadError, Engine, ExecutionMode, NonFiniteInputPolicy, NumericFault, NumericKind,
    NumericOrigin, NumericPass, NumericSite, OcError, Value,
};

use crate::parameter_documents::{Shape, document, source, value};

#[test]
fn public_expression_ids_and_spellings_are_unique_and_contiguous() {
    use oce_api::NumericExpression;
    use std::collections::BTreeSet;

    // The position of each spelling is its public ID. Keep this witness independent of the
    // declaration and check the whole table, including its length.
    let pinned = "\
        angular-frequency checkpoint-difference checkpoint-fraction checkpoint-increment
        clock-tolerance cycle-index decimal-factor delay-elapsed-time delay-threshold delayed-time
        derivative-difference derivative-gain derivative-scale derivative-seed derivative-seed-offset
        derivative-seed-product derivative-term derivative-time dry-air-enthalpy dry-bulb-term
        duty-change dwell-gap elapsed-time elapsed-windows end-time falling-step filter-increment
        filter-numerator filter-step-ratio filtered-value folded-phase hold-elapsed-time
        hold-increment hold-timer humidity-ratio humidity-square-root humidity-to-power-15
        ice-pressure-exponent ice-pressure-power-negative-125 ice-pressure-power-negative-15
        ice-pressure-term-negative-125 ice-pressure-term-negative-15 ice-sublimation-pressure
        integer-table-entry integral-increment integral-sum intercept interpolated-integral
        interpolated-value interpolation-fraction liquid-pressure-exponent-term
        liquid-saturation-pressure log-vapor-pressure lower-hysteresis-threshold minimum-cycle-period
        moisture-contribution multiple normalized-error offset-time percent-humidity periodic-range
        periodic-table-time phase phase-advance pressure-difference previous-maximum
        proof-timer-elapsed-time proportional-plus-derivative proportional-term quotient
        ramp-increment ramp-product reset-integral-term rise rising-step run sample-boundary
        sample-boundary-offset sample-clock-tolerance sample-elapsed-time sample-index sample-phase
        sample-phase-multiple sample-phase-quotient sample-sum scaled-input scaled-phase
        scaled-table-time segment-duration segment-elapsed-time setpoint-minus-measurement
        shift-in-periods slope slope-times-limited-input slope-times-x2 solar-event-seconds
        solar-event-time stage-deadline sum table-difference table-elapsed-time table-increment
        temperature-plus-humidity time-since-anchor timer-threshold unix-time unlimited-output
        upper-hysteresis-threshold vapor-enthalpy vapor-pressure weighted-filter-input weighted-sum
        weighted-term whole-periods window-clock-tolerance window-integral integral-slope
        anti-windup-numerator anti-windup-denominator anti-windup-correction corrected-integral-error
        integral-gain sample-difference first-sample-cutoff";
    let actual = NumericExpression::ALL
        .iter()
        .map(|site| (usize::from(site.id()), site.as_str()));
    assert!(actual.eq(pinned.split_ascii_whitespace().enumerate()));
    assert_eq!(
        pinned
            .split_ascii_whitespace()
            .collect::<BTreeSet<_>>()
            .len(),
        NumericExpression::ALL.len()
    );
}

const MODEL: &[u8] =
    include_bytes!("../../../tests/fixtures/checked_execution/divide_stage.jsonld");
const PATHS: [&str; 3] = [
    "urn:seq#denominator",
    "urn:seq#healthy",
    "urn:seq#numerator",
];

fn loaded(mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    engine.load_cxf(MODEL).unwrap();
    engine
}

#[test]
#[cfg(target_pointer_width = "64")]
#[allow(
    clippy::print_stdout,
    reason = "record the host layout beside the loose ceiling"
)]
fn engine_keeps_checked_storage_out_of_line() {
    // PR #959 attribution: 776 B reference baseline, 1,072 B inline, 784 B out of line.
    let bytes = size_of::<Engine>();
    println!("Engine: {bytes} B");
    assert!(bytes <= 800, "{bytes} B");
}

/// Capture observations before the slot result releases its borrow of the engine.
fn frame(
    engine: &mut Engine,
    named: bool,
    t: f64,
    numerator: f64,
    denominator: f64,
) -> Result<(u64, i64, Vec<String>), OcError> {
    let values = [
        Value::Real(denominator),
        Value::Boolean(false),
        Value::Real(numerator),
    ];
    if named {
        let entries = std::array::from_fn::<_, 3, _>(|i| (PATHS[i], values[i].clone()));
        let plan = engine.prepare_frame(t, &entries)?;
        let done = engine.execute_frame(plan)?;
        Ok((
            done.sequence(),
            done.outputs()[0].1.as_integer().unwrap(),
            done.diagnostics()
                .iter()
                .map(|w| w.message.clone())
                .collect(),
        ))
    } else {
        let slots = engine.frame_slots()?;
        let done = engine.execute_slots(&slots, t, &values)?;
        Ok((
            done.sequence(),
            done.output(0).unwrap().as_integer().unwrap(),
            done.diagnostics()
                .iter()
                .map(|w| w.message.clone())
                .collect(),
        ))
    }
}

#[test]
fn divide_at_the_stage_deadline_is_retryable_and_both_capture_paths_keep_the_last_acceptance() {
    for named in [false, true] {
        let mut checked = loaded(ExecutionMode::Checked);
        let mut reference = loaded(ExecutionMode::Reference);
        let initial = frame(&mut checked, named, 0.0, 0.0, 1.0).unwrap();
        assert_eq!(initial, (1, 0, vec!["first".into(), "second".into()]));
        assert_eq!(
            initial,
            frame(&mut reference, named, 0.0, 0.0, 1.0).unwrap()
        );
        let before = checked.state_snapshot().unwrap();
        let words = checked.state_words().to_vec();
        assert_eq!(words.len(), 8);
        assert_eq!(words[1], 1.0_f64.to_bits(), "Stage's deadline");
        assert!(matches!(frame(&mut checked, named, 1.0, 1.0, 0.0),
            Err(OcError::Numeric { subject: Some(subject), fault: NumericFault {
                kind: NumericKind::PositiveInfinity, origin: NumericOrigin::Block {
                    class: "CDL.Reals.Divide", pass: NumericPass::Emit, site: NumericSite::Output(0), ..
                }, ..
            }}) if &*subject == "urn:seq#divide"));
        assert_eq!(checked.state_words(), words);
        assert_eq!(
            checked.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        let checkpoint = checked.checkpoint().unwrap();
        let expected = frame(&mut reference, named, 1.0, 0.8, 1.0).unwrap();
        assert_eq!(expected.0, 2);
        assert_eq!(frame(&mut checked, named, 1.0, 0.8, 1.0).unwrap(), expected);
        let mut rewind = loaded(ExecutionMode::Reference);
        rewind.restore_checkpoint(&checkpoint).unwrap();
        assert_eq!(
            rewind.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
        assert_eq!(checked.state_words(), reference.state_words());
    }
}

#[test]
fn default_constructors_and_both_load_paths_select_checked_execution() {
    assert_eq!(ExecutionMode::default(), ExecutionMode::Checked);
    let mut plain = Engine::new();
    let mut receipted = Engine::default();
    assert_eq!(plain.execution_mode(), ExecutionMode::Checked);
    assert_eq!(receipted.execution_mode(), ExecutionMode::Checked);
    plain.load_cxf(MODEL).unwrap();
    receipted.load_cxf_with_receipt(MODEL).unwrap();
    assert_eq!(plain.execution_mode(), ExecutionMode::Checked);
    assert_eq!(receipted.execution_mode(), ExecutionMode::Checked);
}

#[test]
fn a_plain_host_refuses_internal_division_by_zero_where_reference_continues() {
    let mut plain = Engine::new();
    plain.load_cxf(MODEL).unwrap();
    let mut reference = loaded(ExecutionMode::Reference);
    let error = frame(&mut plain, true, 0.0, 1.0, 0.0).unwrap_err();
    let OcError::Numeric { subject, fault } = error else {
        panic!("expected a numeric refusal, got {error:?}");
    };
    assert_eq!(subject.as_deref(), Some("urn:seq#divide"));
    assert_eq!(fault.kind, NumericKind::PositiveInfinity);
    assert!(matches!(
        fault.origin,
        NumericOrigin::Block {
            class: "CDL.Reals.Divide",
            pass: NumericPass::Emit,
            site: NumericSite::Output(0),
            ..
        }
    ));
    assert_eq!(frame(&mut reference, true, 0.0, 1.0, 0.0).unwrap().0, 1);
}

#[test]
fn both_reference_continuations_resume_the_stage_hold_in_checked_mode() {
    let mut reference = loaded(ExecutionMode::Reference);
    frame(&mut reference, true, 0.0, 0.0, 1.0).unwrap();
    let snapshot = reference.state_snapshot().unwrap();
    let checkpoint = reference.checkpoint().unwrap();
    let expected = frame(&mut reference, true, 1.0, 0.8, 1.0).unwrap();
    for durable in [false, true] {
        let mut checked = loaded(ExecutionMode::Checked);
        if durable {
            checked.restore_state(&snapshot).unwrap();
        } else {
            checked.restore_checkpoint(&checkpoint).unwrap();
        }
        assert_eq!(
            checked.state_snapshot().unwrap().as_bytes(),
            snapshot.as_bytes()
        );
        let (sequence, y, warnings) = frame(&mut checked, true, 1.0, 0.8, 1.0).unwrap();
        assert_eq!(sequence, 1); // receiving engine's sequence
        assert_eq!(y, expected.1);
        assert_eq!(warnings, expected.2);
        assert_eq!(
            checked.state_snapshot().unwrap().as_bytes(),
            reference.state_snapshot().unwrap().as_bytes()
        );
    }
}

#[test]
fn checked_resume_budgets_the_new_assert_message_in_utf8_bytes() {
    let mut checked = loaded(ExecutionMode::Checked);
    frame(&mut checked, false, 0.0, 0.0, 1.0).unwrap();
    let text = "温度⚠".repeat(128);
    checked.halt().unwrap();
    checked
        .set_param(
            "urn:seq#alarmA.message",
            Value::String(text.as_str().into()),
        )
        .unwrap();
    checked.resume().unwrap();
    assert_eq!(checked.execution_mode(), ExecutionMode::Checked);
    assert_eq!(
        frame(&mut checked, false, 1.0, 0.8, 1.0).unwrap().2,
        [text, "second".into()]
    );
}

#[test]
fn checked_restore_refuses_a_non_finite_reference_output_before_installation() {
    use oce_api::EngineStateError;

    let mut reference = loaded(ExecutionMode::Reference);
    frame(&mut reference, false, 0.0, 0.0, 1.0).unwrap();
    frame(&mut reference, false, 1.0, 1.0, 0.0).unwrap();
    let snapshot = reference.state_snapshot().unwrap();
    let checkpoint = reference.checkpoint().unwrap();
    let mut checked = loaded(ExecutionMode::Checked);
    let before = checked.state_snapshot().unwrap();
    for durable in [true, false] {
        let result = if durable {
            checked.restore_state(&snapshot)
        } else {
            checked.restore_checkpoint(&checkpoint)
        };
        assert!(matches!(result,
            Err(OcError::State(EngineStateError::Numeric { fault: NumericFault {
                kind: NumericKind::PositiveInfinity, origin: NumericOrigin::Block {
                    pass: NumericPass::StateEntry, class: "CDL.Reals.Divide", site: NumericSite::Output(0), ..
                }, ..
            }, subject: Some(iri) })) if iri.as_ref() == "urn:seq#divide"));
        assert_eq!(
            checked.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
    }
}

#[test]
fn ordinary_and_receipted_load_name_each_zero_input_extremum_before_install() {
    use oce_graph::blob::{CheckedBlobError, CheckedExecutable, Executable};
    for class in ["CDL.Reals.MultiMax", "CDL.Reals.MultiMin"] {
        let model = document(&source(class, "Real"), &[value("nin", "0")], &[]);
        let mut reference = Engine::with_execution_mode(ExecutionMode::Reference);
        reference.load_cxf(model.as_bytes()).unwrap();
        let bytes = reference.compile_blob().unwrap().bytes;
        Executable::from_blob(&bytes).unwrap();
        assert!(matches!(CheckedExecutable::from_blob(&bytes),
            Err(CheckedBlobError::Checked(CheckedLoadError::EmptyExtremum { class: found, index: 0 })) if found == class));
        let mut checked = loaded(ExecutionMode::Checked);
        let before = checked.state_snapshot().unwrap();
        for receipt in [false, true] {
            let refusal = if receipt {
                checked
                    .load_cxf_with_receipt(model.as_bytes())
                    .unwrap_err()
                    .into_error()
            } else {
                checked.load_cxf(model.as_bytes()).unwrap_err()
            };
            assert!(
                matches!(&refusal, OcError::CheckedLoad { subject: Some(iri),
                reason: CheckedLoadError::EmptyExtremum { class: found, index: 0 }
            } if iri.as_ref() == "http://example.org#S.blk" && *found == class),
                "{refusal:?}"
            );
            assert_eq!(
                checked.state_snapshot().unwrap().as_bytes(),
                before.as_bytes()
            );
        }
    }
}

#[test]
fn checked_errors_bound_and_escape_the_displayed_iri_but_retain_its_identity() {
    // A format control inside the excerpt, and a three-byte character across its cut.
    let prefix = format!("urn:seq#\u{202e}{}", "a".repeat(497));
    assert_eq!(prefix.len(), 508);
    let iri = format!("{prefix}温{}", "tail".repeat(1024));
    let model = std::str::from_utf8(MODEL)
        .unwrap()
        .replace("urn:seq#divide", &iri);
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    engine.load_cxf(model.as_bytes()).unwrap();
    let err = frame(&mut engine, true, 0.0, 1.0, 0.0).unwrap_err();
    let OcError::Numeric {
        subject: Some(subject),
        fault,
    } = &err
    else {
        panic!("expected a numeric refusal");
    };
    assert_eq!(&**subject, iri);
    let load = OcError::CheckedLoad {
        subject: Some(subject.clone()),
        reason: CheckedLoadError::Numeric(*fault),
    };
    let restore = oce_api::EngineStateError::Numeric {
        subject: Some(subject.clone()),
        fault: *fault,
    };
    let shown = format!("urn:seq#\\u{{202E}}{}…", "a".repeat(497));
    for (error, prefix) in [
        (err.to_string(), "numeric fault"),
        (load.to_string(), "checked load"),
        (restore.to_string(), "numeric restore fault"),
    ] {
        assert_eq!(
            error,
            format!(
                "{prefix} at {shown}: positive infinity in CDL.Reals.Divide (block 2), emit, output port 0"
            )
        );
    }
}

#[test]
fn numeric_sites_display_port_word_and_pinned_expression_names() {
    let deadline = *oce_api::NumericExpression::ALL
        .iter()
        .find(|e| e.as_str() == "stage-deadline")
        .unwrap();
    assert_eq!(deadline.to_string(), "stage-deadline");
    for (site, text) in [
        (NumericSite::Input(1), "input port 1"),
        (NumericSite::Output(2), "output port 2"),
        (
            NumericSite::Expression(deadline),
            "expression stage-deadline",
        ),
        (NumericSite::InternalWord(3), "internal word 3"),
    ] {
        assert_eq!(site.to_string(), text);
    }
}

#[test]
fn a_pulse_overflow_during_seeding_is_refused_by_all_checked_loaders() {
    use oce_graph::blob::{CheckedBlobError, CheckedExecutable, Executable};
    let max = "1.7976931348623157e308";
    let model = document(
        &source("CDL.Reals.Sources.Pulse", "Real"),
        &[
            value("offset", max),
            value("amplitude", max),
            value("period", "1.0"),
        ],
        &[],
    );
    let mut reference = Engine::with_execution_mode(ExecutionMode::Reference);
    reference.load_cxf(model.as_bytes()).unwrap();
    let blob = reference.compile_blob().unwrap();
    Executable::from_blob(&blob.bytes).unwrap();
    let Err(CheckedBlobError::Checked(CheckedLoadError::Numeric(seed))) =
        CheckedExecutable::from_blob(&blob.bytes)
    else {
        panic!("expected a numeric seed refusal");
    };
    assert_eq!(seed.kind, NumericKind::PositiveInfinity);
    assert_eq!(
        seed.origin,
        NumericOrigin::Block {
            index: 0,
            class: "CDL.Reals.Sources.Pulse",
            pass: NumericPass::Seed,
            site: NumericSite::Output(0)
        }
    );
    let mut checked = loaded(ExecutionMode::Checked);
    let before = checked.state_snapshot().unwrap();
    for receipt in [false, true] {
        let error = if receipt {
            checked
                .load_cxf_with_receipt(model.as_bytes())
                .unwrap_err()
                .into_error()
        } else {
            checked.load_cxf(model.as_bytes()).unwrap_err()
        };
        assert_eq!(
            error.to_string(),
            "checked load at http://example.org#S.blk: positive infinity in CDL.Reals.Sources.Pulse (block 0), seed, output port 0"
        );
        assert!(
            matches!(error, OcError::CheckedLoad { reason: CheckedLoadError::Numeric(fault), subject: Some(iri) } if fault == seed && &*iri == "http://example.org#S.blk")
        );
        assert_eq!(
            checked.state_snapshot().unwrap().as_bytes(),
            before.as_bytes()
        );
    }
}

#[test]
fn an_unselected_switch_arm_is_a_connected_boundary_even_under_admit() {
    let bytes = document(
        &Shape {
            class: "CDL.Reals.Switch",
            output: ("y", "Real"),
            inputs: &[("u1", "Real"), ("u2", "Boolean"), ("u3", "Real")],
        },
        &[],
        &[],
    );
    let values = [
        Value::Real(f64::NAN),
        Value::Boolean(false),
        Value::Real(7.0),
    ];
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let mut engine = Engine::with_execution_mode(mode);
        engine.load_cxf_with_receipt(bytes.as_bytes()).unwrap();
        let slots = engine.frame_slots().unwrap();
        assert_eq!(slots.inputs().len(), 3);
        assert!(matches!(
            engine.execute_slots(&slots, 0.0, &values),
            Err(OcError::InputNonFinite(_))
        ));
        engine.set_non_finite_input_policy(NonFiniteInputPolicy::Admit);
        let result = engine.execute_slots(&slots, 0.0, &values);
        if mode == ExecutionMode::Reference {
            assert!(result.unwrap().output(0).unwrap().bit_eq(&Value::Real(7.0)));
        } else {
            assert!(
                matches!(result, Err(OcError::Numeric { subject: Some(path), fault: NumericFault {
                kind: NumericKind::Nan, origin: NumericOrigin::BoundaryInput { slot: 0 }, ..
            }}) if path.as_ref() == "http://example.org#S.u1")
            );
        }
    }
}
