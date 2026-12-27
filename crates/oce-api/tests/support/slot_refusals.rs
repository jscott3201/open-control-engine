//! Refusal parity between the slot entry and the named path, and refusal atomicity (issue #444).
//!
//! For every G36 catalog fixture, after a few accepted frames, each refusal class is submitted to
//! both entries (`support/dual_entry.rs`): every shorter arity, every other scalar type (String
//! included) in every slot,
//! NaN and both infinities in every Real slot under each non-finite policy, and every bad time
//! (NaN, both infinities, beyond `MAX_FRAME_TIME_MAGNITUDE`, before the previous frame). Both must
//! return the same error (variant, path, time) — derived independently here from the slot's
//! definition, not read back from either entry — and after each class the durable snapshot bytes
//! must equal those taken before it on the slot engine, and equal the named engine's. A good frame
//! after the refusals must then agree too. Lifecycle refusals (no load, pending edits, a map from
//! a superseded or foreign incarnation), precedence between classes, and a hostile oversized slot
//! vector (refused before any value is read, allocating nothing) close the matrix.

// Shared helpers, declared once for this binary in its root `facade_allocation_census.rs`:
// `support/blob_corpus.rs`, `support/dual_entry.rs`
// and `../../oce-graph/tests/support/frame_schedule.rs`.
use super::blob_corpus;
use super::dual_entry;
use super::frame_schedule;

use allocation_counter::measure;
use blob_corpus::{FIXTURES, fixture_bytes};
use dual_entry::{DualEntry, Outcome};
use frame_schedule::{input_value, time_at};
use oce_api::{
    FrameSlots, InputDefinition, MAX_FRAME_TIME_MAGNITUDE, NonFiniteInputPolicy, OcError, Value,
    ValueType,
};

pub(crate) const DELAY: &[u8] = include_bytes!("../fixtures/frame_delay.jsonld");

/// Accepted frames before the refusals, so stateful blocks hold non-initial state.
const WARM_FRAMES: u32 = 9;

fn frame(slots: &FrameSlots, k: u32) -> Vec<Value> {
    slots
        .inputs()
        .iter()
        .enumerate()
        .map(|(slot, d)| input_value(d.value_type, d.min.as_ref(), d.max.as_ref(), slot, k))
        .collect()
}

pub(crate) fn debug(error: &OcError) -> String {
    format!("{error:?}")
}

// The `Debug` text of each error a frame is refused with, spelled out because only the facade
// builds one. The text also holds one NaN equal to another and tells -0.0 from 0.0, which `==` does not.
fn missing_input(path: &str) -> String {
    format!("FrameMissingInput {{ path: {path:?} }}")
}

fn input_type(path: &str) -> String {
    format!("InputType {{ path: {path:?} }}")
}

fn input_non_finite(path: &str) -> String {
    format!("InputNonFinite {{ path: {path:?} }}")
}

fn input_domain(path: &str) -> String {
    format!("InputDomain {{ path: {path:?} }}")
}

fn extra_inputs(expected: usize, found: usize) -> String {
    format!("FrameExtraInputs {{ expected: {expected}, found: {found} }}")
}

fn non_finite_time(now: f64) -> String {
    format!("NonFiniteTime {{ now: {now:?} }}")
}

fn time_out_of_range(now: f64) -> String {
    format!("TimeOutOfRange {{ now: {now:?}, limit: {MAX_FRAME_TIME_MAGNITUDE:?} }}")
}

fn time_regression(now: f64, prev: f64) -> String {
    format!("TimeRegression {{ now: {now:?}, prev: {prev:?} }}")
}

/// Submit a frame both entries must refuse with `expected`.
fn refuse(dual: &mut DualEntry, when: &str, time: f64, values: &[Value], expected: &str) {
    match dual.step(time, values) {
        Ok(Outcome::Refused(error)) => assert_eq!(error, expected, "{when}"),
        Ok(Outcome::Accepted { .. }) => panic!("{when}: accepted"),
        Err(error) => panic!("{when}: {error}"),
    }
}

/// The slot engine's snapshot bytes, the comparison base for a class of refusals.
fn snapshot(dual: &DualEntry) -> Vec<u8> {
    dual.slotted.state_snapshot().unwrap().into_bytes()
}

/// After a class of refusals: the slot engine's state is what it was, and equals the named one's.
fn unchanged(dual: &DualEntry, before: &[u8], when: &str) {
    assert_eq!(
        snapshot(dual),
        before,
        "{when}: the slot engine's state moved"
    );
    dual.compare_state()
        .unwrap_or_else(|error| panic!("{when}: {error}"));
}

/// A value of each other scalar type than `value_type`, String included. The corpus has only
/// Real, Integer and Boolean inputs (no registry block has String or Enum signal ports), so every
/// slot is refused a String too. No load holds an Enum or String slot (issue #817); the frame
/// driver's Enum and String checks are pinned in `oce-graph`'s `tests::frame_driver`.
fn wrong_types(value_type: ValueType) -> Vec<Value> {
    [
        Value::Real(0.0),
        Value::Integer(0),
        Value::Boolean(false),
        Value::String("not a signal".into()),
    ]
    .into_iter()
    .filter(|value| value.value_type() != value_type)
    .collect()
}

/// Whether `definition` declares a bound, so `Admit` still refuses the non-finite `x` as a domain
/// violation: any bound refuses NaN, a finite bound refuses the infinity beyond it.
fn domain_refuses(definition: &InputDefinition, x: f64) -> bool {
    // NaN compares as neither ordering, so it fails any present bound.
    let outside = |bound: &Option<Value>, fails: fn(std::cmp::Ordering) -> bool| match bound {
        Some(Value::Real(bound)) => x.partial_cmp(bound).is_none_or(fails),
        _ => false,
    };
    outside(&definition.min, std::cmp::Ordering::is_lt)
        || outside(&definition.max, std::cmp::Ordering::is_gt)
}

/// Every refusal class on one fixture, then one good frame.
fn refusal_matrix(name: &str) -> usize {
    let mut dual = DualEntry::load(&fixture_bytes(name));
    for k in 0..WARM_FRAMES {
        let values = frame(&dual.slots, k);
        dual.step(time_at(k), &values)
            .unwrap_or_else(|error| panic!("{name}: warm frame {k}: {error}"));
    }
    let time = time_at(WARM_FRAMES);
    let good = frame(&dual.slots, WARM_FRAMES);
    let definitions = dual.slots.inputs().to_vec();
    let mut refused = 0;
    let mut admitted = 0;

    // Arity: every shorter vector is missing its first absent slot, on both entries.
    let before = snapshot(&dual);
    for len in 0..good.len() {
        let expected = missing_input(&definitions[len].path);
        refuse(
            &mut dual,
            &format!("{name}: {len} values"),
            time,
            &good[..len],
            &expected,
        );
        refused += 1;
    }
    unchanged(&dual, &before, &format!("{name}: arity"));

    // Type: every other scalar type in every slot.
    for (slot, definition) in definitions.iter().enumerate() {
        for wrong in wrong_types(definition.value_type) {
            let mut values = good.clone();
            values[slot] = wrong;
            let expected = input_type(&definition.path);
            refuse(
                &mut dual,
                &format!("{name}: type of slot {slot}"),
                time,
                &values,
                &expected,
            );
            refused += 1;
        }
    }
    unchanged(&dual, &before, &format!("{name}: types"));

    // Non-finite Reals under Refuse: every Real slot, bounded or not.
    dual.set_policy(NonFiniteInputPolicy::Refuse);
    for (slot, definition) in definitions.iter().enumerate() {
        if definition.value_type != ValueType::Real {
            continue;
        }
        for x in [f64::NAN, -f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut values = good.clone();
            values[slot] = Value::Real(x);
            let expected = input_non_finite(&definition.path);
            refuse(
                &mut dual,
                &format!("{name}: {x} in slot {slot}"),
                time,
                &values,
                &expected,
            );
            refused += 1;
        }
    }
    unchanged(&dual, &before, &format!("{name}: non-finite under Refuse"));

    // Time: non-finite, out of range, and before the previous accepted frame.
    let previous = time_at(WARM_FRAMES - 1);
    let times = [
        (f64::NAN, non_finite_time(f64::NAN)),
        (f64::INFINITY, non_finite_time(f64::INFINITY)),
        (f64::NEG_INFINITY, non_finite_time(f64::NEG_INFINITY)),
        (f64::MAX, time_out_of_range(f64::MAX)),
        (-f64::MAX, time_out_of_range(-f64::MAX)),
        (previous - 1.0, time_regression(previous - 1.0, previous)),
        (-0.0, time_regression(-0.0, previous)),
    ];
    for (bad, expected) in times {
        refuse(
            &mut dual,
            &format!("{name}: time {bad}"),
            bad,
            &good,
            &expected,
        );
        refused += 1;
    }
    unchanged(&dual, &before, &format!("{name}: times"));

    // Non-finite Reals under Admit: a bound refuses them as a domain violation; an unbounded slot
    // accepts them on both entries alike (the frame then commits, at the same time each).
    dual.set_policy(NonFiniteInputPolicy::Admit);
    for (slot, definition) in definitions.iter().enumerate() {
        if definition.value_type != ValueType::Real {
            continue;
        }
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut values = good.clone();
            values[slot] = Value::Real(x);
            let when = format!("{name}: {x} in slot {slot} under Admit");
            if domain_refuses(definition, x) {
                let before = snapshot(&dual);
                let expected = input_domain(&definition.path);
                refuse(&mut dual, &when, time, &values, &expected);
                unchanged(&dual, &before, &when);
                refused += 1;
            } else {
                match dual.step(time, &values) {
                    Ok(Outcome::Accepted { .. }) => admitted += 1,
                    other => panic!("{when}: {other:?}"),
                }
            }
        }
    }

    // A good frame after all of it agrees on both entries.
    // A good frame after all of it agrees on both entries, and its absolute position counts
    // only accepted frames: the warm-up, the admitted non-finite frames and itself.
    match dual.step(time, &good) {
        Ok(Outcome::Accepted { sequence, .. }) => assert_eq!(
            sequence,
            u64::from(WARM_FRAMES) + admitted + 1,
            "{name}: refusals consumed a sequence position"
        ),
        other => panic!("{name}: the good frame after the refusals: {other:?}"),
    }
    dual.compare_state()
        .unwrap_or_else(|error| panic!("{name}: after the good frame: {error}"));
    refused
}

pub(crate) fn every_refusal_class_refuses_both_entries_alike_and_leaves_state_untouched() {
    let mut refused = 0;
    for name in FIXTURES {
        refused += refusal_matrix(name);
    }
    // Seven time refusals per fixture alone; the per-slot classes add the rest.
    assert!(refused > 46 * 7 * 3, "{refused} refusals across the corpus");
}

pub(crate) fn refusal_precedence_is_the_named_path_order_on_both_entries() {
    let mut dual = DualEntry::load(DELAY);
    let [a, b] = ["urn:frame:a", "urn:frame:b"].map(str::to_owned);
    assert_eq!(dual.slots.inputs()[0].path, a);
    dual.step(1.0, &[Value::Real(0.5), Value::Real(2.0)])
        .unwrap();
    let before = snapshot(&dual);
    // Time before arity, arity before type, the lower slot first, type before domain.
    let cases: [(f64, Vec<Value>, String); 5] = [
        (
            f64::NAN,
            vec![Value::Boolean(true)],
            non_finite_time(f64::NAN),
        ),
        (0.5, Vec::new(), time_regression(0.5, 1.0)),
        (2.0, vec![Value::Boolean(true)], missing_input(&b)),
        (
            2.0,
            vec![Value::Real(5.0), Value::Boolean(true)],
            input_domain(&a),
        ),
        (
            2.0,
            vec![Value::Integer(5), Value::Real(f64::NAN)],
            input_type(&a),
        ),
    ];
    for (time, values, expected) in &cases {
        refuse(&mut dual, expected, *time, values, expected);
    }
    // Under Refuse, the non-finite check on `b` follows `a`'s domain check, and precedes `b`'s.
    dual.set_policy(NonFiniteInputPolicy::Refuse);
    refuse(
        &mut dual,
        "domain before a later slot's non-finite value",
        2.0,
        &[Value::Real(5.0), Value::Real(f64::NAN)],
        &input_domain(&a),
    );
    refuse(
        &mut dual,
        "non-finite under Refuse",
        2.0,
        &[Value::Real(0.0), Value::Real(f64::INFINITY)],
        &input_non_finite(&b),
    );
    unchanged(&dual, &before, "precedence");
}

pub(crate) fn an_oversized_slot_vector_is_refused_before_any_value_is_read() {
    let mut dual = DualEntry::load(DELAY);
    dual.step(1.0, &[Value::Real(0.5), Value::Real(2.0)])
        .unwrap();
    let before = snapshot(&dual);
    // A quarter-million cells, every one of the wrong type: only the count is ever examined.
    let hostile = vec![Value::Boolean(true); 1 << 18];
    let mut result = None;
    let census = measure(|| {
        result = Some(
            dual.slotted
                .execute_slots(&dual.slots, 2.0, &hostile)
                .map(|frame| frame.sequence()),
        );
    });
    let error = result.unwrap().unwrap_err();
    assert_eq!(debug(&error), extra_inputs(2, 1 << 18));
    assert_eq!(
        census.count_total, 0,
        "the refusal allocates nothing: {census:?}"
    );
    // One extra cell after two good ones is refused the same way.
    let error = dual
        .slotted
        .execute_slots(
            &dual.slots,
            2.0,
            &[Value::Real(0.5), Value::Real(2.0), Value::Real(0.0)],
        )
        .unwrap_err();
    assert_eq!(debug(&error), extra_inputs(2, 3));
    // A bad time still wins over the count, as it wins over every input check.
    let error = dual
        .slotted
        .execute_slots(&dual.slots, f64::NAN, &hostile)
        .unwrap_err();
    assert!(matches!(error, OcError::NonFiniteTime { .. }), "{error:?}");
    unchanged(&dual, &before, "oversized");
    // An executable with no inputs refuses even one cell.
    let mut engine = oce_api::Engine::new();
    let _ = engine
        .load_cxf(include_bytes!("../fixtures/frame_pre.jsonld"))
        .unwrap();
    let slots = engine.frame_slots().unwrap();
    assert!(slots.inputs().is_empty());
    let error = engine
        .execute_slots(&slots, 0.0, &[Value::Real(0.0)])
        .unwrap_err();
    assert_eq!(debug(&error), extra_inputs(0, 1));
}

pub(crate) fn a_first_frame_at_negative_zero_keeps_its_sign_bit_through_both_entries() {
    let mut dual = DualEntry::load(DELAY);
    let values = [Value::Real(-0.0), Value::Real(2.0)];
    match dual.step(-0.0, &values) {
        Ok(Outcome::Accepted { sequence, .. }) => assert_eq!(sequence, 1),
        other => panic!("{other:?}"),
    }
    let mut fresh = oce_api::Engine::new();
    let _ = fresh.load_cxf(DELAY).unwrap();
    let slots = fresh.frame_slots().unwrap();
    let frame = fresh.execute_slots(&slots, -0.0, &values).unwrap();
    assert_eq!(frame.time().to_bits(), (-0.0_f64).to_bits());
    assert_eq!(frame.sequence(), 1);
    // Equal time, positive zero, is not a regression: -0.0 == 0.0.
    let frame = fresh.execute_slots(&slots, 0.0, &values).unwrap();
    assert_eq!(frame.time().to_bits(), 0.0_f64.to_bits());
    dual.compare_state().unwrap();
}
