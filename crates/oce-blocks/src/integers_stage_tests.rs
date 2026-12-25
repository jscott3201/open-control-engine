//! Scenario tests for `CDL.Integers.Stage`.

use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{Block, BlockKind, IntegerStage, NoopDiagnostics, PortKind, lookup};
use crate::tests::clocked_region::Region;

#[test]
fn update_probes_only_thresholds_skipped_by_emit_or_used_in_settling() {
    use crate::numeric::{Expression, Probe, Site};
    use core::cell::Cell;
    let stage = IntegerStage {
        n: 3,
        hold_duration: 2.0,
        ..IntegerStage::default()
    };
    let initial = init_region(&stage);
    // First tick settles the upper and lower checks to false and true.
    let mut ready = initial.clone();
    tick(&stage, &mut ready, 0.0, 0.0);
    let mut latched = ready.clone();
    latched[6] = 1;
    // (emit, update) for the input, upper expression, lower expression respectively.
    // A rising upper skips lower in emit. Both settled checks then use threshold - h.
    for (pre, t, u, reads) in [
        (&initial, 0.0, 0.0, [(false, true); 3]),
        (&ready, 1.0, 0.0, [(false, true); 3]),
        (&latched, 2.0, 0.0, [(false, true); 3]),
        (&ready, 2.0, 0.0, [(true, false); 3]),
        (
            &ready,
            2.0,
            0.9,
            [(true, false), (true, false), (false, true)],
        ),
    ] {
        for (site, expected) in [
            Site::Input(0),
            Site::Expression(Expression::UpperHysteresisThreshold),
            Site::Expression(Expression::LowerHysteresisThreshold),
        ]
        .into_iter()
        .zip(reads)
        {
            let cell = Cell::new(None);
            let cx = pre
                .ctx(t, &NoopDiagnostics)
                .with_numeric(Probe::recording(&cell).with_nan_at_site(site));
            let inputs = [Value::Real(u)];
            stage.emit_from_state(&cx, &inputs, pre, &mut |_, _| {});
            let emit = cell.take().is_some();
            stage.update_state(&cx, &inputs, &mut pre.clone());
            assert_eq!(
                (emit, cell.get().is_some()),
                expected,
                "{site:?}, t={t}, u={u}"
            );
        }
    }
}

pub(crate) fn init_region(block: &dyn Block) -> Region {
    Region::seeded(block, &ParamTable::default())
}

pub(crate) fn tick(block: &dyn Block, region: &mut Region, t: f64, u: f64) -> i64 {
    let diag = NoopDiagnostics;
    let cx = region.ctx(t, &diag);
    let inputs = [Value::Real(u)];
    let mut out = None;
    block.emit_from_state(&cx, &inputs, region, &mut |idx, val| {
        assert_eq!(idx, 0);
        out = Some(val);
    });
    block.update_state(&cx, &inputs, region);
    region.accept(t);
    match out.expect("Stage emits y") {
        Value::Integer(y) => {
            assert_eq!(
                region[0], // Stored stage y in the state contract.
                y.cast_unsigned(),
                "emit and next_state must agree at {t} with u={u}"
            );
            y
        }
        other => panic!("expected integer y, got {other:?}"),
    }
}

pub(crate) fn run(block: &dyn Block, steps: &[(f64, f64)]) -> (Vec<i64>, Region) {
    let mut region = init_region(block);
    let trace = steps
        .iter()
        .map(|&(t, u)| tick(block, &mut region, t, u))
        .collect();
    (trace, region)
}

pub(crate) fn parameter_table(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

fn registry_trace(parameters: &ParamTable, steps: &[(f64, f64)]) -> Vec<i64> {
    let block = (lookup("CDL.Integers.Stage").unwrap().make)(parameters);
    let mut region = Region::seeded(block.as_ref(), parameters);
    steps
        .iter()
        .map(|&(time, input)| tick(block.as_ref(), &mut region, time, input))
        .collect()
}

#[test]
fn hysteresis_tracks_stage_count_and_changes_the_trace() {
    let derived = parameter_table(&[("n", Value::Integer(4)), ("holdDuration", Value::Real(0.0))]);
    let explicit = parameter_table(&[
        ("n", Value::Integer(4)),
        ("holdDuration", Value::Real(0.0)),
        ("h", Value::Real(0.005)),
    ]);
    let sensitive = parameter_table(&[
        ("n", Value::Integer(4)),
        ("holdDuration", Value::Real(0.0)),
        ("h", Value::Real(0.01)),
    ]);
    let steps = [(0.0, 0.0), (1.0, 0.007), (2.0, 0.007)];
    let derived_trace = registry_trace(&derived, &steps);
    assert_eq!(derived_trace, registry_trace(&explicit, &steps));
    assert_ne!(derived_trace, registry_trace(&sensitive, &steps));
}

fn second_tick_y(block: &dyn Block, u: f64) -> i64 {
    let (trace, _) = run(block, &[(0.0, 0.0), (1.0, u)]);
    trace[1]
}

#[test]
fn source_signature_and_feedthrough_are_pinned() {
    let stage = IntegerStage::default();
    assert_eq!(stage.signature().class_path, "CDL.Integers.Stage");
    assert_eq!(stage.signature().inputs, &[PortKind::Real]);
    assert_eq!(stage.signature().outputs, &[PortKind::Integer]);
    assert_eq!(stage.kind(), BlockKind::Stateful);
    assert_eq!(stage.state_len(), 7);
    assert!(stage.feeds_through(0, 0));
}

#[test]
fn hold_duration_preserves_pre_y_start_until_guard_opens() {
    let stage = IntegerStage {
        n: 4,
        hold_duration: 2.0,
        h: 0.05,
        pre_y_start: 0,
    };
    let (got, _) = run(
        &stage,
        &[(0.0, 1.0), (1.0, 1.0), (2.0, 1.0), (3.0, 0.0), (4.0, 0.0)],
    );
    assert_eq!(got, [0, 0, 4, 4, 1]);
}

#[test]
fn elapsed_deadline_remains_valid_while_the_stage_condition_is_inactive() {
    let stage = IntegerStage {
        n: 4,
        hold_duration: 2.0,
        h: 0.05,
        pre_y_start: 0,
    };
    let (_, region) = run(&stage, &[(0.0, 0.0), (10.0, 0.0)]);
    assert!(f64::from_bits(region[1]) < 10.0);
    stage.validate_state(&region, 10.0, 10.0).unwrap();
}

#[test]
fn stage_thresholds_are_lower_inclusive_and_top_threshold_selects_n() {
    let stage = IntegerStage {
        n: 4,
        hold_duration: 0.0,
        h: 0.001,
        pre_y_start: 0,
    };
    assert_eq!(second_tick_y(&stage, 0.25_f64.next_down()), 1);
    assert_eq!(second_tick_y(&stage, 0.25), 2);
    assert_eq!(second_tick_y(&stage, 0.5_f64.next_down()), 2);
    assert_eq!(second_tick_y(&stage, 0.5), 3);
    assert_eq!(second_tick_y(&stage, 0.75_f64.next_down()), 3);
    assert_eq!(second_tick_y(&stage, 0.75), 4);
}

#[test]
fn hysteresis_holds_stage_until_lower_band_is_crossed() {
    let stage = IntegerStage {
        n: 4,
        hold_duration: 0.0,
        h: 0.05,
        pre_y_start: 0,
    };
    let (got, _) = run(
        &stage,
        &[
            (0.0, 0.0),
            (1.0, 0.31),
            (2.0, 0.46),
            (3.0, 0.44),
            (4.0, 0.19),
        ],
    );
    assert_eq!(got, [0, 2, 2, 2, 1]);
}

#[test]
fn zero_is_not_clamped_away_despite_output_min_annotation() {
    let stage = IntegerStage {
        n: 4,
        hold_duration: 0.0,
        h: 0.05,
        pre_y_start: 3,
    };
    let (got, _) = run(&stage, &[(0.0, 0.0), (1.0, -0.10), (2.0, 0.0)]);
    assert_eq!(got, [3, 0, 0]);
}

#[test]
fn when_condition_must_rearm_before_another_event_fires() {
    let stage = IntegerStage {
        n: 4,
        hold_duration: 0.0,
        h: 0.05,
        pre_y_start: 3,
    };
    let (got, _) = run(&stage, &[(0.0, 0.06), (1.0, -0.10), (2.0, 0.06)]);
    assert_eq!(got, [3, 3, 3]);
}

#[test]
fn n_one_uses_single_zero_threshold() {
    let stage = IntegerStage {
        n: 1,
        hold_duration: 0.0,
        h: 0.02,
        pre_y_start: 0,
    };
    let (got, _) = run(&stage, &[(0.0, 0.0), (1.0, 0.03), (2.0, 0.0)]);
    assert_eq!(got, [0, 1, 1]);
}

/// The region after one frame at `t`: the seven state words (`y`, `tNext`, the upper and lower
/// thresholds, the stored `checkUpper`, `checkLower` and `when` condition) and the frame's time
/// as the region's clock.
fn words(y: i64, t_next: f64, upper: f64, lower: f64, checks: [u64; 3], t: f64) -> Region {
    Region::after(
        vec![
            y.cast_unsigned(),
            t_next.to_bits(),
            upper.to_bits(),
            lower.to_bits(),
            checks[0],
            checks[1],
            checks[2],
        ],
        t,
    )
}

#[test]
fn emitted_trace_and_state_words_are_deterministic() {
    let stage = IntegerStage {
        n: 4,
        hold_duration: 1.5,
        h: 0.05,
        pre_y_start: 0,
    };
    let steps = [
        (0.0, 0.0),
        (1.0, 0.31),
        (1.5, 0.31),
        (2.0, 0.44),
        (3.0, 0.19),
        (3.5, 0.19),
    ];
    let first = run(&stage, &steps);
    let second = run(&stage, &steps);
    assert_eq!(first.0, second.0);
    assert_eq!(first.1, second.1);
    assert_eq!(first.0, [0, 0, 2, 2, 1, 1]);
    // The words after every frame, derived by hand from `Stage.mo` and the settled-state rule.
    // The two firing frames (1.5 s and 3 s) store the checks against the thresholds they assign
    // and the condition against the `tNext` they assign: false, where the single evaluation
    // before issue #874 stored `checkUpper` true and the condition true at 1.5 s.
    let mut region = init_region(&stage);
    let mut after = Vec::new();
    for &(t, u) in &steps {
        tick(&stage, &mut region, t, u);
        after.push(region.clone());
    }
    assert_eq!(
        after,
        [
            words(0, 1.5, 0.0, 0.0, [0, 1, 0], 0.0),
            words(0, 1.5, 0.0, 0.0, [1, 1, 0], 1.0),
            words(2, 3.0, 0.5, 0.25, [0, 1, 0], 1.5),
            words(2, 3.0, 0.5, 0.25, [0, 1, 0], 2.0),
            words(1, 4.5, 0.25, 0.0, [0, 1, 0], 3.0),
            words(1, 4.5, 0.25, 0.0, [0, 1, 0], 3.5),
        ]
    );
    assert_eq!(first.1, after[5]);
}

/// A `Stage` with the source's default hysteresis, `h = 0.02 / n`.
pub(crate) fn stage_with_default_hysteresis(
    n: i64,
    hold_duration: f64,
    pre_y_start: i64,
) -> IntegerStage {
    IntegerStage {
        n,
        hold_duration,
        h: 0.02 / n as f64,
        pre_y_start,
    }
}

/// The outputs over one-second frames from 0 s, each holding one of `inputs`.
pub(crate) fn outputs_at_one_second_frames(stage: &IntegerStage, inputs: &[f64]) -> Vec<i64> {
    let steps: Vec<(f64, f64)> = inputs
        .iter()
        .enumerate()
        .map(|(frame, u)| (frame as f64, *u))
        .collect();
    run(stage, &steps).0
}

// The four tests below pin behaviour of the source's own equations that a reader would not
// expect: with `holdDuration = 0` the `when` condition `checkUpper or not checkLower` can become
// true for good, and the output then stops following `u`. OpenModelica 1.27.1 running the pinned
// `Stage.mo` gives these outputs frame for frame (issue #874; `oce-conformance`'s
// `open_modelica_stage.rs`, traces `top_latch`, `start_high_*`, `negative`, `zero_entry` and
// `one_stage`).

#[test]
fn zero_hold_never_leaves_the_top_stage_and_a_hold_does() {
    let mut inputs = vec![0.0, 0.2, 0.2, 0.6, 0.6, 0.0, 0.0, 0.0, 0.0, 0.0, 0.7];
    inputs.resize(20, 0.0);
    let zero_hold = stage_with_default_hysteresis(2, 0.0, 0);
    let mut stuck_at_the_top = vec![0, 1, 1];
    stuck_at_the_top.resize(20, 2);
    assert_eq!(
        outputs_at_one_second_frames(&zero_hold, &inputs),
        stuck_at_the_top
    );
    let held = stage_with_default_hysteresis(2, 5.0, 0);
    assert_eq!(
        outputs_at_one_second_frames(&held, &inputs),
        [0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1]
    );
}

#[test]
fn zero_hold_keeps_pre_y_start_when_the_input_starts_above_the_hysteresis() {
    for n in [1, 2, 4] {
        let zero_hold = stage_with_default_hysteresis(n, 0.0, 0);
        assert_eq!(
            outputs_at_one_second_frames(&zero_hold, &[0.8; 20]),
            [0; 20],
            "n={n}"
        );
        // With a hold the first event is at the hold's end, and takes the stage of `u`.
        let held = stage_with_default_hysteresis(n, 3.0, 0);
        let mut staged = vec![0, 0, 0];
        staged.resize(20, n);
        assert_eq!(
            outputs_at_one_second_frames(&held, &[0.8; 20]),
            staged,
            "n={n}"
        );
    }
    // Whatever the input does afterwards.
    let mut moving = vec![0.8, 0.8, 0.3, 0.8, 0.8, 0.1, 0.1, 0.9, 0.9];
    moving.resize(20, 0.3);
    let zero_hold = stage_with_default_hysteresis(2, 0.0, 0);
    assert_eq!(outputs_at_one_second_frames(&zero_hold, &moving), [0; 20]);
    let held = stage_with_default_hysteresis(2, 3.0, 0);
    let mut staged = vec![0, 0, 0, 2, 2, 2];
    staged.resize(20, 1);
    assert_eq!(outputs_at_one_second_frames(&held, &moving), staged);
    // A start value other than 0 is kept the same way, through a negative sample too.
    let mut negative = vec![0.5, -0.1, 0.5, 1.0, 1.0, 1.0, 1.0, 0.3, 0.3, 0.3, 0.3, 0.3];
    negative.resize(20, 0.0);
    let zero_hold = stage_with_default_hysteresis(4, 0.0, 2);
    assert_eq!(outputs_at_one_second_frames(&zero_hold, &negative), [2; 20]);
    let held = stage_with_default_hysteresis(4, 3.0, 2);
    assert_eq!(
        outputs_at_one_second_frames(&held, &negative),
        [2, 2, 2, 4, 4, 4, 4, 4, 4, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1]
    );
}

#[test]
fn zero_hold_never_leaves_zero_after_a_negative_sample_and_a_hold_does() {
    let mut inputs = vec![0.0, -0.1, 0.6, 0.6, 0.2, 1.0, 0.0, 0.6, 0.6, -0.1];
    inputs.resize(20, 0.7);
    let zero_hold = stage_with_default_hysteresis(2, 0.0, 1);
    let mut stuck_at_zero = vec![1];
    stuck_at_zero.resize(20, 0);
    assert_eq!(
        outputs_at_one_second_frames(&zero_hold, &inputs),
        stuck_at_zero
    );
    let held = stage_with_default_hysteresis(2, 2.0, 1);
    assert_eq!(
        outputs_at_one_second_frames(&held, &inputs),
        [1, 1, 2, 2, 1, 1, 1, 2, 2, 0, 0, 2, 2, 2, 2, 2, 2, 2, 2, 2]
    );
}

#[test]
fn zero_hold_single_stage_turns_on_once_and_a_hold_turns_it_off_again() {
    let mut inputs = vec![0.0, 0.5, 1.0, -0.1, 0.5, 0.0, 1.0, -0.1, -0.1];
    inputs.resize(20, 0.5);
    let zero_hold = stage_with_default_hysteresis(1, 0.0, 0);
    let mut stuck_on = vec![0];
    stuck_on.resize(20, 1);
    assert_eq!(outputs_at_one_second_frames(&zero_hold, &inputs), stuck_on);
    let held = stage_with_default_hysteresis(1, 2.0, 0);
    assert_eq!(
        outputs_at_one_second_frames(&held, &inputs),
        [0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]
    );
}

/// `u` crossing the stage 2 threshold on consecutive one-second frames (`alternate` in
/// `open_modelica_stage.rs`).
pub(crate) fn input_crossing_a_threshold_every_frame() -> Vec<f64> {
    let mut inputs = vec![
        0.0, 0.2, 0.6, 0.2, 0.6, 0.2, 0.6, 0.6, 0.2, 0.2, 0.0, 0.6, 0.0,
    ];
    inputs.resize(20, 0.6);
    inputs
}

/// A hold of one frame period follows `u` across the stage 2 threshold, as OpenModelica running
/// the pinned `Stage.mo` does (`alternate` at a 1 s hold in `open_modelica_stage.rs`): the frame
/// that fires stores the condition against the `tNext` it assigns, which is false, so the next
/// frame at or after the hold's end has a rising edge. Before issue #874 the block stored the
/// first evaluation's condition, true, and stopped at the top stage (0 1 1 1 2 2 ...). A hold of
/// half a frame gives the same output (every frame is at or after the hold's end; that hold is
/// off the frame grid, where no tool run stands behind this output). A zero hold stops at the
/// top stage, as in OpenModelica: there the condition is true for good.
#[test]
fn a_hold_of_one_frame_period_follows_the_input_and_a_zero_hold_stops_at_the_top_stage() {
    let inputs = input_crossing_a_threshold_every_frame();
    let mut follows = vec![0, 1, 2, 1, 2, 1, 2, 2, 1, 1, 1, 2, 1];
    follows.resize(20, 2);
    for hold in [0.5, 1.0] {
        let stage = stage_with_default_hysteresis(2, hold, 0);
        assert_eq!(
            outputs_at_one_second_frames(&stage, &inputs),
            follows,
            "hold {hold}"
        );
    }
    let mut stops_at_the_top = vec![0, 1];
    stops_at_the_top.resize(20, 2);
    let zero_hold = stage_with_default_hysteresis(2, 0.0, 0);
    assert_eq!(
        outputs_at_one_second_frames(&zero_hold, &inputs),
        stops_at_the_top
    );
}

#[test]
fn a_hold_up_to_the_frame_period_still_stages_an_input_that_starts_above_the_hysteresis() {
    // Before any event the hold is not like 0: `tNext` starts at the hold, so the condition is
    // false at the first frame and rises at the first frame at or past the hold.
    for hold in [0.5, 1.0] {
        let stage = stage_with_default_hysteresis(2, hold, 0);
        let mut staged = vec![0];
        staged.resize(20, 2);
        assert_eq!(
            outputs_at_one_second_frames(&stage, &[0.8; 20]),
            staged,
            "hold {hold}"
        );
    }
    let zero_hold = stage_with_default_hysteresis(2, 0.0, 0);
    assert_eq!(
        outputs_at_one_second_frames(&zero_hold, &[0.8; 20]),
        [0; 20]
    );
}

#[test]
fn a_hold_longer_than_the_frame_period_follows_an_input_crossing_a_threshold() {
    let inputs = input_crossing_a_threshold_every_frame();
    let stage = stage_with_default_hysteresis(2, 2.0, 0);
    // An event at most every 2 s, each taking the stage of its frame's `u`: the output leaves
    // the top stage at 8 s and comes back to it at 11 s. (The OpenModelica pilot holds this
    // trace at 0 and 1 s only; the equations iterated to a fixed point give this output too.)
    assert_eq!(
        outputs_at_one_second_frames(&stage, &inputs),
        [0, 0, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2]
    );
}

/// The source equations' literal stage search (the loop `stage_for_u` replaced), kept here as
/// the oracle for the exact binary search.
fn literal_source_stage(n: i64, u: f64) -> i64 {
    let n = n.max(1);
    let threshold = |stage_idx: i64| (stage_idx - 1) as f64 / n as f64;
    if u >= threshold(n) {
        return n;
    }
    for i in 2..=n {
        if u < threshold(i) && u >= threshold(i - 1) {
            return i - 1;
        }
    }
    0
}

fn stage_with_n(n: i64) -> IntegerStage {
    IntegerStage {
        n,
        hold_duration: 0.0,
        h: 0.001,
        pre_y_start: 0,
    }
}

/// Inputs that probe every threshold of an `n`-stage block exactly and one ulp either side, plus
/// the non-finite and signed-zero edge values.
fn probe_inputs(n: i64) -> Vec<f64> {
    let mut inputs = vec![
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -0.0,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        1.0,
        2.0,
        -1.0,
        f64::MAX,
        f64::MIN,
    ];
    for k in 1..=n {
        let threshold = (k - 1) as f64 / n as f64;
        inputs.extend([threshold, threshold.next_down(), threshold.next_up()]);
    }
    inputs
}

#[test]
fn exact_stage_search_matches_the_literal_source_loop_on_every_threshold() {
    for n in [-3, 0, 1, 2, 3, 4, 5, 7, 10, 64, 100, 257, 1000, 4099] {
        let stage = stage_with_n(n);
        for u in probe_inputs(n.max(1)) {
            assert_eq!(
                stage.stage_for_u(u),
                literal_source_stage(n, u),
                "n={n} u={u:e} (bits {:#x})",
                u.to_bits()
            );
        }
    }
}

#[test]
fn exact_stage_search_matches_the_literal_source_loop_on_a_dense_input_sweep() {
    for n in [3, 6, 9, 11, 49, 333] {
        let stage = stage_with_n(n);
        for step in -20..=2_020 {
            let u = f64::from(step) / 2_000.0;
            assert_eq!(
                stage.stage_for_u(u),
                literal_source_stage(n, u),
                "n={n} u={u}"
            );
        }
    }
}

/// A hostile authored `n` must not stall a tick: the source loop would run `n - 1` iterations on
/// every stage event. The exact search answers in at most `64` halvings even at `i64::MAX`, so
/// this test finishing at all is the bound; the answers are checked against the threshold
/// definition (the loop itself is infeasible to run at this `n`).
#[test]
fn hostile_stage_count_answers_in_logarithmic_steps_without_overflow() {
    for n in [i64::MAX, i64::MAX - 1, 1 << 53, (1 << 53) + 1, 1 << 40] {
        let stage = stage_with_n(n);
        let threshold = |k: i64| (k - 1) as f64 / n as f64;
        assert_eq!(stage.stage_for_u(1.0), n, "u=1 selects every stage, n={n}");
        assert_eq!(
            stage.stage_for_u(f64::NAN),
            0,
            "NaN selects no stage, n={n}"
        );
        assert_eq!(
            stage.stage_for_u(-0.5),
            0,
            "negative u selects no stage, n={n}"
        );
        for u in [0.0, 0.25, 0.5, 0.75, 0.999_999] {
            let y = stage.stage_for_u(u);
            assert!((1..n).contains(&y), "n={n} u={u} y={y}");
            assert!(
                threshold(y) <= u && u < threshold(y + 1),
                "n={n} u={u} y={y}"
            );
        }
    }
    // Through the block API: a registry-built Stage with an `i64::MAX` stage count ticks.
    let parameters = parameter_table(&[
        ("n", Value::Integer(i64::MAX)),
        ("holdDuration", Value::Real(0.0)),
        ("h", Value::Real(0.0)),
    ]);
    let trace = registry_trace(&parameters, &[(0.0, 0.0), (1.0, 1.0), (2.0, 0.5)]);
    assert_eq!(trace[1], i64::MAX);
}
