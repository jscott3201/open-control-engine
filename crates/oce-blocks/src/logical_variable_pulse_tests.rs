//! Scenario tests for `CDL.Logical.VariablePulse`.

use crate::numeric::Expression;
use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{Block, BlockKind, LogicalVariablePulse, NoopDiagnostics, ParamRule, PortKind, lookup};
use crate::pulse_lattice_rounding_tests::reference_cycle_high_at;
use crate::pulse_lattice_tests::{
    LARGE_STARTS, Lattice, Misreads, NEAR_ZERO_STARTS, TICKS_PER_SECOND, lattices, runs,
};
use crate::tests::clocked_region::Region;

fn init_region(block: &dyn Block) -> Region {
    Region::seeded(block, &ParamTable::default())
}

#[test]
fn a_stored_timer_only_counts_when_a_pending_edge_consults_it() {
    use crate::numeric::{Fault, NonFinite, Probe, Site};
    let block = LogicalVariablePulse::default();
    let mut region = init_region(&block);
    assert!(!tick_at(&block, &mut region, 0.0, 0.0));
    for (stored_timer, duty, fault) in [
        (f64::MAX, 0.0, false),
        (0.0, 1.0, false),
        (f64::MAX, 1.0, true),
    ] {
        // Exercise an already populated timer word without stepping through an unbounded trace.
        region[3] = stored_timer.to_bits();
        let cell = core::cell::Cell::new(None);
        let ctx = region
            .ctx(f64::MAX / 4.0, &NoopDiagnostics)
            .with_numeric(Probe::recording(&cell));
        let inputs = [Value::Real(duty)];
        block.emit_from_state(&ctx, &inputs, &region, &mut |_, value| {
            assert!(value.bit_eq(&Value::Boolean(duty == 1.0)))
        });
        assert_eq!(
            cell.get(),
            fault.then_some(Fault {
                site: Site::Expression(Expression::HoldTimer),
                kind: NonFinite::PositiveInfinity
            })
        );
    }
}

fn tick_at(block: &dyn Block, region: &mut Region, t: f64, u: f64) -> bool {
    let diag = NoopDiagnostics;
    let cx = region.ctx(t, &diag);
    let inputs = [Value::Real(u)];
    let mut out = None;
    block.emit_from_state(&cx, &inputs, region, &mut |idx, val| {
        assert_eq!(idx, 0, "VariablePulse has one output");
        let Value::Boolean(y) = val else {
            panic!("expected Boolean output, got {val:?}");
        };
        out = Some(y);
    });
    block.update_state(&cx, &inputs, region);
    region.accept(t);
    out.expect("VariablePulse must emit one output")
}

fn run(block: &dyn Block, steps: &[(f64, f64)]) -> Vec<bool> {
    let mut region = init_region(block);
    steps
        .iter()
        .map(|&(t, u)| tick_at(block, &mut region, t, u))
        .collect()
}

fn parameter_table(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

fn registry_trace(parameters: &ParamTable, steps: &[(f64, f64)]) -> Vec<bool> {
    let block = (lookup("CDL.Logical.VariablePulse").unwrap().make)(parameters);
    let mut region = Region::seeded(block.as_ref(), parameters);
    steps
        .iter()
        .map(|&(time, input)| tick_at(block.as_ref(), &mut region, time, input))
        .collect()
}

#[test]
fn minimum_hold_tracks_period_and_changes_the_trace() {
    let derived = parameter_table(&[("period", Value::Real(1.0))]);
    let explicit = parameter_table(&[
        ("period", Value::Real(1.0)),
        ("minTruFalHol", Value::Real(0.01)),
    ]);
    let sensitive = parameter_table(&[
        ("period", Value::Real(1.0)),
        ("minTruFalHol", Value::Real(0.05)),
    ]);
    let steps = [
        (0.0, 0.01),
        (0.011, 0.01),
        (0.02, 0.01),
        (1.0, 0.01),
        (1.011, 0.01),
    ];
    let derived_trace = registry_trace(&derived, &steps);
    assert_eq!(derived_trace, registry_trace(&explicit, &steps));
    assert_ne!(derived_trace, registry_trace(&sensitive, &steps));
}

fn variable_pulse(period: f64, delta_u: f64, min_true_false_hold: f64) -> LogicalVariablePulse {
    LogicalVariablePulse {
        period,
        delta_u,
        min_true_false_hold,
    }
}

#[test]
fn registry_rules_pin_source_parameter_bounds_and_warning() {
    assert_eq!(
        lookup("CDL.Logical.VariablePulse").unwrap().param_rules(),
        &[
            ParamRule::Required {
                name: "period",
                kind: oce_model::ValueType::Real
            },
            ParamRule::RealGreaterOrEqual {
                name: "deltaU",
                min: 0.001,
            },
            ParamRule::RealLessOrEqualConstant {
                name: "deltaU",
                max: 0.5,
            },
            ParamRule::RealGreaterOrEqual {
                name: "minTruFalHol",
                min: 1e-37,
            },
            ParamRule::RealGreaterOrEqualScaledWarning {
                left: "period",
                right: "minTruFalHol",
                factor: 2.0,
            },
        ]
    );
}

#[test]
fn signature_and_state_contract_are_pinned() {
    let block = LogicalVariablePulse::default();
    assert_eq!(block.kind(), BlockKind::Stateful);
    assert_eq!(block.state_len(), 4);
    assert!(block.feeds_through(0, 0));
    assert_eq!(block.signature().class_path, "CDL.Logical.VariablePulse");
    assert_eq!(block.signature().inputs, &[PortKind::Real]);
    assert_eq!(block.signature().outputs, &[PortKind::Boolean]);

    let entry = lookup("CDL.Logical.VariablePulse").expect("registry entry");
    let constructed = (entry.make)(&ParamTable::default());
    assert_eq!(
        constructed.signature().class_path,
        "CDL.Logical.VariablePulse"
    );
}

#[test]
fn constant_zero_and_one_inputs_are_constant_outputs() {
    let block = variable_pulse(4.0, 0.01, 0.04);
    assert_eq!(
        run(&block, &[(0.0, 0.0), (1.0, 0.0), (4.0, 0.0)]),
        vec![false, false, false]
    );
    assert_eq!(
        run(&block, &[(0.0, 1.0), (1.0, 1.0), (4.0, 1.0)]),
        vec![true, true, true]
    );
}

#[test]
fn duty_ratio_boundaries_are_rising_inclusive_and_falling_exclusive() {
    let block = variable_pulse(4.0, 0.01, 0.04);
    assert_eq!(
        run(
            &block,
            &[
                (0.0, 0.75),
                (2.999_999, 0.75),
                (3.0, 0.75),
                (3.5, 0.75),
                (4.0, 0.75)
            ]
        ),
        vec![true, true, false, false, true]
    );
}

#[test]
fn width_changes_above_delta_reset_cycle_anchor() {
    let block = variable_pulse(4.0, 0.125, 0.04);
    assert_eq!(
        run(
            &block,
            &[(0.0, 0.25), (1.0, 0.25), (2.0, 0.375), (2.0, 0.75)]
        ),
        vec![true, false, false, true],
        "diff equal to deltaU must not reset, but a larger diff starts a new pulse at the same time"
    );
}

#[test]
fn minimum_hold_delays_output_change_after_width_reset() {
    let block = variable_pulse(3.0, 0.01, 1.0);
    assert_eq!(
        run(
            &block,
            &[
                (0.0, 0.5),
                (1.5, 0.5),
                (1.6, 0.9),
                (2.49, 0.9),
                (2.6, 0.9),
                (3.2, 0.5),
                (4.7, 0.5),
                (5.0, 0.5),
            ],
        ),
        vec![true, false, false, false, true, true, false, false]
    );
}

#[test]
fn short_period_uses_adjusted_period_from_minimum_hold_warning_path() {
    let block = variable_pulse(0.0, 0.01, 1.0);
    assert_eq!(
        run(&block, &[(0.0, 0.5), (0.75, 0.5), (1.02, 0.5)]),
        vec![true, true, false],
        "adjustedPeriod=max(period,2.02*minTruFalHol) keeps t=0.75 high and t=1.02 low"
    );
}

#[test]
fn direct_invalid_timing_parameters_degrade_without_panicking() {
    let block = variable_pulse(f64::NAN, f64::NAN, -1.0);
    assert_eq!(
        run(&block, &[(0.0, 0.5), (0.5, 0.5), (1.0, 0.5)]),
        vec![true, false, true]
    );

    let non_finite_input = variable_pulse(1.0, 0.01, 0.01);
    assert_eq!(run(&non_finite_input, &[(0.0, f64::NAN)]), vec![false]);
}

#[test]
fn repeated_runs_are_deterministic() {
    let block = variable_pulse(3.0, 0.01, 1.0);
    let steps = [
        (0.0, 0.5),
        (1.5, 0.5),
        (1.6, 0.9),
        (2.49, 0.9),
        (2.6, 0.9),
        (3.2, 0.5),
        (4.7, 0.5),
        (5.0, 0.5),
    ];
    let mut left_region = init_region(&block);
    let left = steps
        .iter()
        .map(|&(t, u)| tick_at(&block, &mut left_region, t, u))
        .collect::<Vec<_>>();
    let mut right_region = init_region(&block);
    let right = steps
        .iter()
        .map(|&(t, u)| tick_at(&block, &mut right_region, t, u))
        .collect::<Vec<_>>();
    assert_eq!(left, right);
    assert_eq!(left_region, right_region);
}

/// `frames` frames of a clock that adds `dt` to `t0` once per frame, all at duty ratio `u`.
fn product_frames(t0: f64, dt: f64, frames: i32, u: f64) -> Vec<(f64, f64)> {
    (0..frames).map(|k| (t0 + f64::from(k) * dt, u)).collect()
}

#[test]
fn a_frame_a_rounding_short_of_a_cycle_start_opens_the_cycle() {
    // Issue #910: frame 6 of a 0.3 s clock is 1.7999999999999998, a rounding short of the fourth
    // cycle's start at 1.8 s. The window before compared the frame time raw against that start
    // rounded to six decimals, 1.8, and read the frame as in the third cycle, a frame late.
    let block = variable_pulse(0.6, 0.01, 0.001);
    let expected: Vec<bool> = (0..12).map(|k| k % 2 == 0).collect();
    assert_eq!(run(&block, &product_frames(0.0, 0.3, 12, 0.5)), expected);
}

#[test]
fn cycles_keep_their_frames_from_a_large_anchor() {
    // A year in, one unit of the clock is 3.7e-9 s, 1.2e-8 of a 0.3 s cycle: 1e-9 alone puts the
    // frame on the fall of a third of a cycle, t0 + 4 * 0.1, a rounding short and reads it true.
    let block = variable_pulse(0.3, 0.01, 0.001);
    let expected: Vec<bool> = (0..9).map(|k| k % 3 == 0).collect();
    assert_eq!(
        run(&block, &product_frames(31_536_000.0, 0.1, 9, 1.0 / 3.0)),
        expected
    );
    let block = variable_pulse(0.6, 0.01, 0.001);
    let expected: Vec<bool> = (0..8).map(|k| k % 2 == 0).collect();
    assert_eq!(
        run(&block, &product_frames(1e9 + 0.7, 0.3, 8, 0.5)),
        expected
    );
}

/// How far the source's rounding moves a cycle start of the sweeps' periods of 2/3 s and 4/3 s:
/// `k * period` is a whole number of microseconds plus a third or two thirds of one.
const THIRD_OF_A_MICROSECOND: f64 = 1.0 / 3.0e6;

/// Whether the lattice's tolerance at frame time `t` on anchor `t0` covers a third of a
/// microsecond: its cost `1e-9 * period + 4 * ulp(max(|t|, |t0|))` exceeds it. A run's frame is
/// off its instant, measured from the anchor, by at most a unit in the last place, so the frame
/// before a start the rounding moved later reads as on that start exactly when it does; panics
/// where the two are within a unit, which no sweep reaches (the margin is at least 1.4e-7 s).
fn tolerance_covers_the_rounding(t: f64, t0: f64, period: f64) -> bool {
    let scale = t.abs().max(t0.abs());
    let unit = scale.next_up() - scale;
    let margin = 1e-9 * period + 4.0 * unit - THIRD_OF_A_MICROSECOND;
    assert!(
        margin.abs() > unit,
        "t {t}: margin {margin:e}, unit {unit:e}"
    );
    margin > 0.0
}

/// The source's cycle on the sweep's frames, from integer arithmetic on the frame index: frame
/// `k` of a run on `lattice` whose anchor is the run's first frame, at time `t`.
///
/// Cycle `c` starts at `round(c * period, 6)`, half away from zero. In ticks of 1/30 s,
/// `c * period` is `c * cell_ticks / 30` s: a whole number of microseconds plus
/// `(c * cell_ticks) mod 3` thirds of one, since 1e6 / 30 is 100000 / 3 and 100000 is 1 mod 3.
/// Rounded down, the start comes before the integer step that opens the cycle on the frame the
/// lattice names, and the cycle ends a third of a microsecond before the frame that names its
/// end: the frames are the lattice's. Rounded up, both edges come a third of a microsecond after
/// the frames that name them, so the cycle's true frames are the next ones along, unless the
/// tolerance covers that third, when each frame counts as on its edge and they are the lattice's.
fn source_cycle_oracle(lattice: Lattice, k: i64, t: f64, t0: f64) -> bool {
    let nominal = lattice.oracle(k, 0);
    let cycle = k.div_euclid(lattice.frames_per_cell);
    let rounds_up = (cycle * lattice.cell_ticks).rem_euclid(3) == 2;
    if !rounds_up || tolerance_covers_the_rounding(t, t0, lattice.period()) {
        return nominal;
    }
    let frame = k.rem_euclid(lattice.frames_per_cell);
    (1..=lattice.high_frames).contains(&frame)
}

/// Drives `VariablePulse` over every run from `starts`, a fresh block per run so the cycle anchor
/// is the run's first frame, and requires every frame to read as the source's cycle names it.
/// Answers what the rejected rules, with the same rounded starts, would have misread on the same
/// frames.
fn variable_pulse_sweep(starts: &[i64]) -> Misreads {
    let mut misreads = Misreads::default();
    let mut moved = 0_usize;
    for run in runs(starts) {
        let lattice = run.lattice;
        let (period, width) = (lattice.period(), lattice.width());
        let block = variable_pulse(period, 0.01, 0.001);
        let mut region = init_region(&block);
        let t0 = run.times[0];
        for (k, &t) in (0_i64..).zip(&run.times) {
            let expected = source_cycle_oracle(lattice, k, t, t0);
            assert_eq!(
                tick_at(&block, &mut region, t, width),
                expected,
                "{lattice:?} on the {:?} clock from tick {}: frame {k} at {t}",
                run.clock,
                run.start
            );
            moved += usize::from(expected != lattice.oracle(k, 0));
            misreads.count_by(expected, |tolerance| {
                reference_cycle_high_at(t, t0, period, width, tolerance)
            });
        }
    }
    // The rounding moves frames of the 2/3 s and 4/3 s lattices near time zero and a year in
    // (at 1e9 s and beyond the tolerance covers it), and every sweep has such a start.
    assert!(moved > 0, "{misreads:?}");
    misreads
}

#[test]
fn cycle_edges_fall_on_the_frames_they_name_near_time_zero() {
    let misreads = variable_pulse_sweep(&NEAR_ZERO_STARTS);
    assert!(misreads.is_a_share(misreads.exact_floor), "{misreads:?}");
}

#[test]
fn cycle_edges_fall_on_the_frames_they_name_at_large_magnitudes_of_time() {
    let misreads = variable_pulse_sweep(&LARGE_STARTS);
    assert!(
        misreads.is_a_share(misreads.index_tolerance_alone),
        "{misreads:?}"
    );
}

#[test]
fn a_summed_clock_from_time_zero_reads_every_frame_as_named_for_six_thousand_frames() {
    // Near time zero a clock that adds its period stays inside the tolerance for 6000 frames; its
    // drift past that is the host's to prevent (`docs/host-responsibilities.md`). The source's
    // rounded starts move the cycles of the 2/3 s and 4/3 s lattices as on an exact clock.
    for lattice in lattices() {
        let block = variable_pulse(lattice.period(), 0.01, 0.001);
        let mut region = init_region(&block);
        let dt = lattice.frame_ticks as f64 / TICKS_PER_SECOND as f64;
        let mut t = 0.0;
        for k in 0..6000 {
            assert_eq!(
                tick_at(&block, &mut region, t, lattice.width()),
                source_cycle_oracle(lattice, k, t, 0.0),
                "{lattice:?}: frame {k} at {t}"
            );
            t += dt;
        }
    }
}

#[test]
fn cycle_starts_are_rounded_to_six_decimals_as_the_source_does() {
    // Issue #1179. The source writes the cycle start as t0 + round(k * period, 6) and its end as
    // that start plus u * period. With a period of 1/3 s the second cycle starts at 0.333333 s
    // (rounded down) and is true until 0.333333 + 1/6 = 0.4999996667 s; the third starts at
    // 0.666667 s (rounded up) and is true until 0.8333336667 s. On a 1/6 s clock the third
    // cycle therefore opens and closes one frame late, as the source's own instants put it:
    // before this change the engine read [T, F, T, F, T, F, T] here.
    let block = variable_pulse(1.0 / 3.0, 0.01, 0.001);
    let sixths: Vec<(f64, f64)> = (0..7).map(|k| (f64::from(k) / 6.0, 0.5)).collect();
    assert_eq!(
        run(&block, &sixths),
        vec![true, false, true, false, false, true, true]
    );
    // Off the frame grid: false after the rounded fall of the second cycle and before the
    // rounded start of the third, true on that start.
    assert_eq!(
        run(
            &block,
            &[
                (0.0, 0.5),
                (0.499_999_9, 0.5),
                (0.5, 0.5),
                (0.666_666_8, 0.5),
                (0.666_667, 0.5),
            ]
        ),
        vec![true, false, false, false, true]
    );
}

#[test]
fn full_duty_reads_false_before_a_start_the_rounding_moves_later() {
    // Period 2/3 s on a 1/3 s clock: the cycle at 2/3 starts at 0.666667, so at u >= 1 the frame
    // on 2/3 is false, as the source's `time >= t_sta` is; the cycle at 4/3 starts earlier
    // (1.333333) and opens on its frame. Before issue #1179 every frame read true.
    let block = variable_pulse(2.0 / 3.0, 0.01, 0.001);
    for u in [1.0, 1.5, f64::INFINITY] {
        let steps: Vec<(f64, f64)> = (0..7).map(|k| (f64::from(k) / 3.0, u)).collect();
        assert_eq!(
            run(&block, &steps),
            [true, true, false, true, true, true, true],
            "u {u}"
        );
    }
}

#[test]
fn a_long_period_counts_the_frame_on_its_integer_step_as_on_the_moved_start() {
    // The tolerance's cost, 1e-9 * period plus four units of the clock, exceeds the third of a
    // microsecond the rounding moves a start once the period passes about 333 s. At 2000/3 s
    // the source starts the second cycle at 666.666667 s and reads the frame on 2000/3 s false;
    // the engine counts that frame as on the start and reads it true, at u = 0.5 and at u = 1.
    // That is the tolerance's documented cost (a frame up to it before an edge counts as on it),
    // not a wrong answer. At 200/3 s the cost is below the move and the frame reads false.
    for (period, second) in [(2000.0 / 3.0, true), (200.0 / 3.0, false)] {
        for u in [0.5, 1.0] {
            let block = variable_pulse(period, 0.01, 0.001);
            assert_eq!(
                run(&block, &[(0.0, u), (period, u)]),
                [true, second],
                "period {period}, u {u}"
            );
        }
    }
}

#[test]
fn a_long_period_counts_the_frame_before_its_moved_end_as_on_it() {
    // The mirror at a falling edge. At 2000/3 s and u = 0.5 the second cycle ends at
    // 666.666667 + 1000/3 = 1000.0000003 s, so the source reads the frame at 1000 s true; the
    // tolerance's cost, 6.7e-7 s, exceeds the third of a microsecond to that end, so the engine
    // counts the frame as on the end and reads it false: the same documented cost, not a wrong
    // answer. At 200/3 s (end 100.0000003 s, a cost of 6.7e-8 s) the frame at 100 s reads true.
    for (period, frame, high) in [(2000.0 / 3.0, 1000.0, false), (200.0 / 3.0, 100.0, true)] {
        let block = variable_pulse(period, 0.01, 0.001);
        assert_eq!(
            run(&block, &[(0.0, 0.5), (frame, 0.5)]),
            [true, high],
            "period {period}"
        );
    }
}

#[test]
fn the_rounding_is_of_the_time_since_the_cycle_anchor() {
    // Period 1/3 s, deltaU 0.125. A change of exactly deltaU keeps the anchor at 0, and the frame
    // at 0.1 + 2/3 is in the cycle from 0.666667 (u 0.375: true); a larger change re-anchors the
    // cycle at 0.1, and the same frame is then before that cycle's rounded start 0.1 + 0.666667.
    // The minimum hold is 1e-9 s so that the output follows the cycle a third of a microsecond on.
    let block = variable_pulse(1.0 / 3.0, 0.125, 1e-9);
    let frame = 0.1 + 2.0 / 3.0;
    let kept = [
        (0.0, 0.25),
        (0.1, 0.375),
        (frame, 0.375),
        (0.1 + 0.666_667, 0.375),
    ];
    assert_eq!(run(&block, &kept), [true, true, true, true]);
    let reset = [
        (0.0, 0.25),
        (0.1, 0.5),
        (frame, 0.5),
        (0.1 + 0.666_667, 0.5),
    ];
    assert_eq!(run(&block, &reset), [true, true, false, true]);
}

#[test]
fn a_cycle_start_too_large_to_round_reads_false_and_reports_the_overflow() {
    // round(k * period, 6) scales by 1e6 first: a cycle start of 1e303 s overflows to +inf, the
    // source's t_sta is +inf and its cycle false. Checked execution sees the scaled value.
    use crate::numeric::{Fault, NonFinite, Probe, Site};
    let block = variable_pulse(1.0, 0.01, 0.01);
    for (t, fault) in [(1e302, None), (1e303, Some(Expression::ScaledPhase))] {
        let mut region = init_region(&block);
        assert!(tick_at(&block, &mut region, 0.0, 0.5));
        let cell = core::cell::Cell::new(None);
        let ctx = region
            .ctx(t, &NoopDiagnostics)
            .with_numeric(Probe::recording(&cell));
        let mut out = None;
        block.emit_from_state(&ctx, &[Value::Real(0.5)], &region, &mut |_, value| {
            out = Some(value);
        });
        let expected = fault.map(|expression| Fault {
            site: Site::Expression(expression),
            kind: NonFinite::PositiveInfinity,
        });
        assert_eq!(cell.get(), expected, "t {t}");
        if fault.is_some() {
            assert!(out.is_some_and(|value| value.bit_eq(&Value::Boolean(false))));
        }
    }
}

#[test]
fn narrow_duty_ratios_take_a_quarter_of_their_stretch_as_tolerance() {
    // A true stretch of 2^-48 of a 1 s cycle: a quarter of it before the start reads as on it,
    // and a quarter of it before the fall as on the fall.
    let stretch: f64 = 1.0 / 281_474_976_710_656.0;
    let quarter = stretch / 4.0;
    let block = variable_pulse(1.0, 0.01, 1e-30);
    let frames = [
        0.0,
        0.5,
        (1.0 - quarter).next_down(),
        1.0 - quarter,
        (1.0 + stretch - quarter).next_down(),
        1.0 + stretch - quarter,
    ];
    let steps: Vec<(f64, f64)> = frames.iter().map(|&t| (t, stretch)).collect();
    assert_eq!(
        run(&block, &steps),
        vec![true, false, false, true, true, false]
    );
    // A false stretch one unit wide: the frame on it is false, the next start true.
    let widest = 1.0_f64.next_down();
    let steps = [
        (0.0, widest),
        (0.5, widest),
        (widest, widest),
        (1.0, widest),
    ];
    assert_eq!(run(&block, &steps), vec![true, true, false, true]);
}

#[test]
fn duty_ratios_outside_the_open_unit_interval_read_as_the_source_arithmetic_gives() {
    // The source's t_end = t_sta + u * period: no frame of the cycle lies before it for u <= 0
    // (or -inf, or NaN), every frame from t_sta does for u >= 1. With a period of 1 s the
    // rounding moves no t_sta, so every frame is true there.
    let block = variable_pulse(1.0, 0.01, 0.01);
    for (u, expected) in [
        (-0.5, false),
        (0.0, false),
        (1.0, true),
        (1.5, true),
        (f64::INFINITY, true),
        (f64::NEG_INFINITY, false),
        (f64::NAN, false),
    ] {
        assert_eq!(
            run(&block, &[(0.0, u), (0.5, u), (0.75, u)]),
            vec![expected; 3],
            "u {u}"
        );
    }
}

#[test]
fn a_non_finite_duty_ratio_changes_the_output_only_after_the_hold() {
    let block = variable_pulse(4.0, 0.01, 1.0);
    let steps = [
        // Zero duty starts the false hold.
        (0.0, 0.0),
        // +inf requests true before the false hold expires.
        (0.5, f64::INFINITY),
        // The false hold expires; +inf turns the output on.
        (1.0, f64::INFINITY),
        // NaN requests false during the true hold.
        (1.5, f64::NAN),
        // The true hold expires; NaN turns the output off.
        (2.0, f64::NAN),
        // +inf turns it back on at the next expiry.
        (3.0, f64::INFINITY),
        // -inf turns it off once the new true hold expires.
        (4.0, f64::NEG_INFINITY),
    ];
    assert_eq!(
        run(&block, &steps),
        [false, false, true, true, false, true, false]
    );
}

#[test]
fn frames_whose_time_is_not_finite_read_false() {
    let block = variable_pulse(1.0, 0.01, 0.01);
    for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(run(&block, &[(t, 0.5)]), vec![false], "t {t}");
        assert_eq!(run(&block, &[(t, 1.0)]), vec![false], "t {t}, u 1");
        assert_eq!(run(&block, &[(t, f64::INFINITY)]), vec![false], "t {t}");
    }
}

#[test]
fn a_minimum_hold_that_overflows_the_adjusted_period_reads_false() {
    // A minimum hold above about 8.9e307 s makes the adjusted period max(period, 2.02 *
    // minTruFalHol) +inf. The source's cycle start is then NaN (0 * inf) and its cycle false; the
    // pulse lattice reads a period that is not finite as false too, where an unguarded quotient
    // of 0 would read every frame true.
    assert_eq!(1e308 * 2.02, f64::INFINITY);
    let block = variable_pulse(4.0, 0.01, 1e308);
    for u in [1.0, 1.5, 1e308, f64::INFINITY] {
        assert_eq!(
            run(&block, &[(0.0, u)]),
            [false],
            "overflowed period, u {u}"
        );
    }
    assert_eq!(
        run(&block, &[(0.0, 0.5), (1.0, 0.5), (4.0, 0.5), (8.0, 0.5)]),
        vec![false; 4]
    );
    // Below the overflow the period is the hold's 2.02 times and the cycle opens at t0.
    let block = variable_pulse(4.0, 0.01, 1e307);
    assert_eq!(run(&block, &[(0.0, 0.5), (1.0, 0.5)]), vec![true; 2]);
}

#[test]
fn an_overflowed_cycle_index_closes_the_window_even_at_full_duty() {
    // The difference can overflow, or a finite difference can overflow on division.
    for (start, period) in [(-1e308, 1.0), (0.0, 0.25)] {
        let block = variable_pulse(period, 0.01, 0.01);
        for u in [0.5, 1.0, 1.5, f64::INFINITY] {
            assert_eq!(
                run(&block, &[(start, u), (1e308, u)]),
                [true, false],
                "start {start}, u {u}"
            );
        }
    }
}
