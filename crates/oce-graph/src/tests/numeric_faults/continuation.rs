//! First faults at seed, entry, and update boundaries.

use super::*;
use crate::tick::check_continuation;
use NonFinite::{Nan, PositiveInfinity};
use Value::{Boolean, Real};

fn entry(b: &ModelBuilder, state: &RunState) -> Result<(), EvaluationFault> {
    check_continuation(
        &b.model,
        &b.blocks,
        &state.slots,
        &state.words,
        &state.values,
        Probe::recording(&Cell::new(None)),
    )
}

#[test]
fn first_live_seed_precedes_source_emissions_and_later_state_slots() {
    let mut b = ModelBuilder::default();
    let (_, _, out) = b.block_real(make("CDL.Reals.Sources.Constant", &[("k", Real(7.0))]));
    let (bad, _, _) = b.block_real(make(
        "CDL.Reals.IntegratorWithReset",
        &[("y_start", Real(f64::INFINITY))],
    ));
    b.block_real(make(
        "CDL.Reals.IntegratorWithReset",
        &[("y_start", Real(f64::NAN))],
    ));
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    state.words.fill(0);
    state.values[out[0].0 as usize] = Real(0.0);
    assert_eq!(
        seed_state(
            &b.model,
            &b.blocks,
            &state.slots,
            &mut state.words,
            &mut state.values,
            Probe::recording(&Cell::new(None))
        ),
        Err(expected(bad, Pass::Seed, Site::State(0), PositiveInfinity))
    );
    assert_eq!(state.words[state.slots[1].offset], 0);
    assert!(state.values[out[0].0 as usize].bit_eq(&Real(0.0)));
}

/// The loader and the blob decoder refuse a non-finite `holdDuration`; a model built by hand can
/// carry one, and `Stage` seeds its next-check time from it. Nothing marks a seeded region any
/// more (no class stores a previous time), so the seed itself is refused; before, the model loaded
/// and a frame was refused.
#[test]
fn a_stage_seeded_from_a_non_finite_hold_is_refused_at_the_seed() {
    for (hold, fault) in [
        (30.0, None),
        (f64::INFINITY, Some(PositiveInfinity)),
        (f64::NAN, Some(Nan)),
    ] {
        let mut b = ModelBuilder::default();
        let params = [("n", Value::Integer(2)), ("holdDuration", Real(hold))];
        let (id, _, _) = b.block_real(make("CDL.Integers.Stage", &params));
        b.model.blocks[id.0 as usize].params = param_table(&params);
        let mut state = allocate_state(&b.model, &b.blocks).unwrap();
        assert_eq!(
            seed_state(
                &b.model,
                &b.blocks,
                &state.slots,
                &mut state.words,
                &mut state.values,
                Probe::recording(&Cell::new(None))
            ),
            fault.map_or(Ok(()), |kind| Err(expected(
                id,
                Pass::Seed,
                Site::State(1),
                kind
            ))),
            "holdDuration {hold}"
        );
    }
}

#[test]
fn an_overflowing_interval_is_refused_where_it_is_emitted_and_is_live_on_entry() {
    let mut b = ModelBuilder::default();
    let (first, input, out) = b.block_real(make("CDL.Reals.IntegratorWithReset", &[]));
    let (_, later, _) = b.block_real(make("CDL.Reals.IntegratorWithReset", &[]));
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    // The first frame holds both inputs; 2 s of `f64::MAX` overflow in the advance, which raises
    // no fault: the emission of the first integrator does.
    state.values[input[0].0 as usize] = Real(f64::MAX);
    state.values[later[0].0 as usize] = Real(1.0);
    observed_tick(&b, &schedule, &mut state, clock.frame(0.0)).unwrap();
    let mut reference = state.clone();
    let frame = clock.frame(2.0);
    tick_once(&b.model, &schedule, &b.blocks, &mut reference, frame);
    assert_eq!(
        observed_tick(&b, &schedule, &mut state, frame),
        Err(expected(
            first,
            Pass::Emit,
            Site::Output(0),
            PositiveInfinity
        ))
    );
    // The advance ran over both blocks before the emission stopped at the first.
    assert_eq!(state.words[0], f64::INFINITY.to_bits());
    assert_eq!(state.words[state.slots[1].offset], 2.0f64.to_bits());
    assert_eq!(reference.words[state.slots[1].offset], 2.0f64.to_bits());
    // The stored output comes first, then the state word behind it.
    for (stored, site) in [(f64::INFINITY, Site::Output(0)), (0.0, Site::State(0))] {
        reference.values[out[0].0 as usize] = Real(stored);
        assert_eq!(
            entry(&b, &reference),
            Err(expected(first, Pass::StateEntry, site, PositiveInfinity))
        );
    }
    reference.values[out[0].0 as usize] = Real(f64::NAN);
    assert_eq!(
        entry(&b, &reference),
        Err(expected(first, Pass::StateEntry, Site::Output(0), Nan))
    );
}

#[test]
fn recorded_pid_reset_back_solves_i_from_the_advanced_derivative_history() {
    let params = ParamTable {
        values: vec![
            (
                "controllerType".into(),
                Value::Enum {
                    class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
                    ordinal: 4,
                },
            ),
            ("k".into(), Real(1.0)),
            ("Ti".into(), Real(1.0)),
            ("Td".into(), Real(1.0)),
            ("Nd".into(), Real(1.0)),
            ("y_reset".into(), Real(5.0)),
            ("yMax".into(), Real(100.0)),
            ("yMin".into(), Real(-100.0)),
        ],
    };
    let mut b = ModelBuilder::default();
    let (id, inputs, outputs) =
        b.block_real((lookup("CDL.Reals.PIDWithReset").unwrap().make)(&params));
    b.model.blocks[id.0 as usize].params = params;
    let schedule = compile(&b.model, &b.blocks).unwrap();
    let mut state = allocate_state(&b.model, &b.blocks).unwrap();
    let mut clock = Clock::default();
    // xD starts at the first error, 1, and is still 1 at the reset: D = 2 - 1 and xI = 5 - 2 - 1.
    // A second later D = e^-1 and the held error of 2 has added 2.
    for (t, setpoint, trigger, y) in [
        (0.0, 1.0, false, 1.0),
        (1.0, 2.0, true, 5.0),
        (2.0, 2.0, true, 6.367_879_441_171_443),
    ] {
        state.values[inputs[0].0 as usize] = Real(setpoint);
        state.values[inputs[2].0 as usize] = Boolean(trigger);
        observed_tick(&b, &schedule, &mut state, clock.frame(t)).unwrap();
        assert!(state.values[outputs[0].0 as usize].bit_eq(&Real(y)));
        if t == 1.0 {
            assert_eq!(
                state.words,
                [2.0, 1.0, 2.0]
                    .map(f64::to_bits)
                    .into_iter()
                    .chain([1])
                    .collect::<Vec<_>>()
            );
        }
    }
    // The integral, the derivative filter and the held error are Real words; the trigger is not.
    for word in 0..3 {
        let mut state = state.clone();
        state.words[word] = f64::NAN.to_bits();
        assert_eq!(
            entry(&b, &state),
            Err(expected(id, Pass::StateEntry, Site::State(word), Nan))
        );
    }
}
