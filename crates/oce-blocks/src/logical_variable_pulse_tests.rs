//! Scenario tests for `CDL.Logical.VariablePulse`.

use crate::numeric::Expression;
use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{
    Block, BlockKind, Ctx, LogicalVariablePulse, NoopDiagnostics, ParamRule, PortKind, lookup,
};
use crate::pulse_lattice_tests::{
    LARGE_STARTS, Misreads, NEAR_ZERO_STARTS, TICKS_PER_SECOND, lattices, runs,
};

fn init_region(block: &dyn Block) -> Vec<u64> {
    let mut region = vec![0u64; block.state_len()];
    block.init_state(&mut region, &ParamTable::default());
    region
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
        let ctx = Ctx::new(f64::MAX / 4.0, &NoopDiagnostics).with_numeric(Probe::recording(&cell));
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

fn tick_at(block: &dyn Block, region: &mut [u64], t: f64, u: f64) -> bool {
    let diag = NoopDiagnostics;
    let cx = Ctx::new(t, &diag);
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
    let mut region = vec![0; block.state_len()];
    block.init_state(&mut region, parameters);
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
    assert_eq!(block.state_len(), 5);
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

/// Drives `VariablePulse` over every run from `starts`, a fresh block per run so the cycle anchor
/// is the run's first frame, and requires every frame to read as the oracle names it. Answers what
/// the rejected rules would have misread on the same frames.
fn variable_pulse_sweep(starts: &[i64]) -> Misreads {
    let mut misreads = Misreads::default();
    for run in runs(starts) {
        let lattice = run.lattice;
        let block = variable_pulse(lattice.period(), 0.01, 0.001);
        let mut region = init_region(&block);
        let t0 = run.times[0];
        for (k, &t) in (0_i64..).zip(&run.times) {
            let expected = lattice.oracle(k, 0);
            assert_eq!(
                tick_at(&block, &mut region, t, lattice.width()),
                expected,
                "{lattice:?} on the {:?} clock from tick {}: frame {k} at {t}",
                run.clock,
                run.start
            );
            misreads.count(t, t0, lattice, expected);
        }
    }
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
    // drift past that is the host's to prevent (`docs/host-responsibilities.md`).
    for lattice in lattices() {
        let block = variable_pulse(lattice.period(), 0.01, 0.001);
        let mut region = init_region(&block);
        let dt = lattice.frame_ticks as f64 / TICKS_PER_SECOND as f64;
        let mut t = 0.0;
        for k in 0..6000 {
            assert_eq!(
                tick_at(&block, &mut region, t, lattice.width()),
                lattice.oracle(k, 0),
                "{lattice:?}: frame {k} at {t}"
            );
            t += dt;
        }
    }
}

#[test]
fn cycle_starts_are_not_rounded_to_six_decimals() {
    // The source writes the cycle start as t0 + round(k * period, 6): with a period of 1/3 s it
    // puts the second cycle at 0.333333 s (true until 0.4999997 s) and the third at 0.666667 s.
    // The engine keeps the lattice t0 + k * period: true at 0.4999999 s and at 0.6666668 s.
    let block = variable_pulse(1.0 / 3.0, 0.01, 0.001);
    assert_eq!(
        run(
            &block,
            &[
                (0.0, 0.5),
                (0.499_999_9, 0.5),
                (0.5, 0.5),
                (0.666_666_8, 0.5)
            ]
        ),
        vec![true, true, false, true]
    );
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
    // (or -inf, or NaN), every frame does for u >= 1.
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
