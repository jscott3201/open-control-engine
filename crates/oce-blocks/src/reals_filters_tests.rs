//! Tests for the `CDL.Reals` slew block plus the dynamic-block contracts shared with
//! `MovingAverage` (whose own suite is `reals_moving_average_tests`). Expected traces are the
//! continuous solution of the vendored equation with the input held from frame to frame
//! (`docs/design/block-wise-hold.md` §2): exact by hand where it is a straight line, and otherwise
//! the double nearest it, computed by script in exact rational arithmetic around one 90-digit
//! exponential. The rules of the frame driver's passes are in `interval_rules`; the `Derivative`
//! suite lives in `reals_filters_derivative_tests` (split along the behavioral sub-topic).

use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{Block, BlockKind, Diagnostics, LimitSlewRate, MovingAverage, NoopDiagnostics, lookup};
use crate::held_input_test_support::{larger, units_of};
use crate::tests::clocked_region::Region;

mod interval_rules;

fn input(u: f64) -> [Value; 1] {
    [Value::Real(u)]
}

fn init_region(block: &dyn Block) -> Region {
    Region::seeded(block, &ParamTable::default())
}

/// The output at `t` for `u`, without taking the frame.
fn emitted(block: &dyn Block, region: &Region, t: f64, u: f64) -> Value {
    let mut out = region.emitted(block, t, &input(u));
    assert_eq!(out.len(), 1, "dynamic Reals block must emit one output");
    out.remove(0)
}

fn tick_with_diag(
    block: &dyn Block,
    region: &mut Region,
    t: f64,
    u: f64,
    diag: &dyn Diagnostics,
) -> Value {
    let mut out = region.frame(block, t, &input(u), diag);
    assert_eq!(out.len(), 1, "dynamic Reals block must emit one output");
    out.remove(0)
}

fn tick(block: &dyn Block, region: &mut Region, t: f64, u: f64) -> Value {
    let diag = NoopDiagnostics;
    tick_with_diag(block, region, t, u, &diag)
}

fn drive(block: &dyn Block, steps: &[(f64, f64)]) -> (Vec<Value>, Region) {
    let mut region = init_region(block);
    let mut trace = Vec::with_capacity(steps.len());
    for &(t, u) in steps {
        trace.push(tick(block, &mut region, t, u));
    }
    (trace, region)
}

fn parameter_table(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    }
}

fn registry_trace(parameters: &ParamTable, steps: &[(f64, f64)]) -> Vec<Value> {
    let block = (lookup("CDL.Reals.LimitSlewRate").unwrap().make)(parameters);
    let mut region = Region::seeded(block.as_ref(), parameters);
    steps
        .iter()
        .map(|&(time, input)| tick(block.as_ref(), &mut region, time, input))
        .collect()
}

fn values_bit_equal(left: &[Value], right: &[Value]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.bit_eq(right))
}

#[test]
fn falling_slew_rate_tracks_raising_rate_and_changes_the_trace() {
    let derived = parameter_table(&[
        ("raisingSlewRate", Value::Real(2.0)),
        ("Td", Value::Real(0.01)),
    ]);
    let explicit = parameter_table(&[
        ("raisingSlewRate", Value::Real(2.0)),
        ("fallingSlewRate", Value::Real(-2.0)),
        ("Td", Value::Real(0.01)),
    ]);
    let sensitive = parameter_table(&[
        ("raisingSlewRate", Value::Real(2.0)),
        ("fallingSlewRate", Value::Real(-4.0)),
        ("Td", Value::Real(0.01)),
    ]);
    let steps = [(0.0, 10.0), (1.0, -10.0), (2.0, -10.0)];
    let derived_trace = registry_trace(&derived, &steps);
    assert!(values_bit_equal(
        &derived_trace,
        &registry_trace(&explicit, &steps)
    ));
    assert!(!values_bit_equal(
        &derived_trace,
        &registry_trace(&sensitive, &steps)
    ));
}

fn assert_trace_bits(got: &[Value], want: &[u64]) {
    assert_eq!(got.len(), want.len());
    for (idx, (got, want)) in got.iter().zip(want).enumerate() {
        let want = Value::Real(f64::from_bits(*want));
        assert!(got.bit_eq(&want), "trace[{idx}] got {got:?}, want {want:?}");
    }
}

fn assert_real_bits(got: &Value, want: u64) {
    let want = Value::Real(f64::from_bits(want));
    assert!(got.bit_eq(&want), "got {got:?}, want {want:?}");
}

#[test]
fn the_rate_limiter_feeds_through_and_the_moving_average_does_not() {
    let blocks: [(&dyn Block, bool); 2] = [
        (&LimitSlewRate::default(), true),
        (&MovingAverage::default(), false),
    ];
    for (block, feeds_through) in blocks {
        assert_eq!(block.kind(), BlockKind::Stateful);
        assert_eq!(block.signature().inputs.len(), 1);
        assert_eq!(block.signature().outputs.len(), 1);
        assert_eq!(block.feeds_through(0, 0), feeds_through);
    }
    assert_eq!(LimitSlewRate::default().state_len(), 2);
    assert_eq!(MovingAverage::default().state_len(), 6 + 2 * 2052);
}

#[test]
fn dynamic_reals_outputs_canonicalize_nan_bits() {
    let negative_nan = f64::from_bits(0xfff8_0000_0000_0000);

    let slew = LimitSlewRate {
        enable: false,
        ..LimitSlewRate::default()
    };
    assert_real_bits(
        &emitted(&slew, &init_region(&slew), 0.0, negative_nan),
        0x7ff8000000000000,
    );

    // The average shows its input a frame later.
    let (trace, _) = drive(
        &MovingAverage::default(),
        &[(0.0, negative_nan), (1.0, 1.0)],
    );
    assert_trace_bits(&trace, &[0, 0x7ff8000000000000]);
}

fn real(value: &Value) -> f64 {
    match value {
        Value::Real(y) => *y,
        other => panic!("expected a Real, got {other:?}"),
    }
}

/// `got` within the kernel's stated 13 units in the last place of `scale`, the larger operand.
#[track_caller]
fn assert_near(got: f64, want: f64, scale: f64) {
    let units = units_of(scale, got, want);
    assert!(
        units <= 13.0,
        "got {got:e}, want {want:e}: {units} units of {scale:e}"
    );
}

#[test]
fn limit_slew_rate_moves_at_the_limits_and_passes_through_when_disabled() {
    let block = LimitSlewRate {
        raising_slew_rate: 2.0,
        falling_slew_rate: -3.0,
        td: 0.1,
        enable: true,
    };
    // Each interval moves toward the input of the frame that starts it: up at 2 for a second,
    // down at 3 for the next. The last input shows only in the held word.
    let steps = [(0.0, 0.0), (1.0, 10.0), (2.0, -10.0), (3.0, 7.0)];
    let (trace, region) = drive(&block, &steps);
    assert_trace_bits(&trace, &[0.0, 0.0, 2.0, -1.0].map(f64::to_bits));
    assert_eq!(region[..], [(-1.0f64).to_bits(), 7.0f64.to_bits()]);

    let disabled = LimitSlewRate {
        enable: false,
        ..LimitSlewRate::default()
    };
    let (trace, region) = drive(&disabled, &[(0.0, 5.0), (1.0, -7.0)]);
    assert_trace_bits(&trace, &[5.0f64.to_bits(), (-7.0f64).to_bits()]);
    assert_eq!(region[..], [(-7.0f64).to_bits(); 2]);
}

#[test]
fn limit_slew_rate_lag_is_the_exact_exponential_and_a_long_frame_reaches_the_input() {
    // A hundred time constants a frame: the output is the held input itself, bit for bit.
    let fast = LimitSlewRate {
        raising_slew_rate: 1_000.0,
        falling_slew_rate: -1_000.0,
        td: 0.01,
        enable: true,
    };
    let (trace, _) = drive(&fast, &[(0.0, 0.1), (1.0, 21.3), (2.0, 0.7), (3.0, 0.7)]);
    assert_trace_bits(&trace, &[0.1, 0.1, 21.3, 0.7].map(f64::to_bits));

    // Inside the band of 100: y moves from 0.3 toward 0.5 by 1 - e^-h.
    let lag = LimitSlewRate {
        raising_slew_rate: 100.0,
        falling_slew_rate: -100.0,
        td: 1.0,
        enable: true,
    };
    let (trace, region) = drive(&lag, &[(0.0, 0.3), (0.1, 0.5), (0.2, 0.5), (0.4, 0.1)]);
    assert_trace_bits(&trace[..2], &[0.3f64.to_bits(); 2]);
    // 0.5 - 0.2 e^-0.1 and 0.5 - 0.2 e^-0.3.
    assert_near(real(&trace[2]), 0.319_032_516_392_808_05, 0.5);
    assert_near(real(&trace[3]), 0.351_836_355_863_656_4, 0.5);
    assert_eq!(region[0], real(&trace[3]).to_bits());
}

#[test]
fn limit_slew_rate_reads_its_input_at_the_first_frame_only_and_is_deterministic() {
    let block = LimitSlewRate {
        raising_slew_rate: 10.0,
        falling_slew_rate: -10.0,
        td: 1.0,
        enable: true,
    };
    let mut region = init_region(&block);
    for u in [1.0, 2.0] {
        assert_real_bits(&emitted(&block, &region, 0.0, u), u.to_bits());
    }
    tick(&block, &mut region, 0.0, 1.0);
    for u in [1.0, 2.0] {
        assert_real_bits(&emitted(&block, &region, 0.5, u), 1.0f64.to_bits());
    }
    let disabled = LimitSlewRate {
        enable: false,
        ..block
    };
    let mut region = init_region(&disabled);
    tick(&disabled, &mut region, 0.0, 1.0);
    for u in [1.0, 2.0] {
        assert_real_bits(&emitted(&disabled, &region, 0.5, u), u.to_bits());
    }

    let steps = [(0.0, 0.1), (0.1, 0.4), (0.3, -0.2), (0.6, 0.7)];
    let (trace_a, region_a) = drive(&block, &steps);
    let (trace_b, region_b) = drive(&block, &steps);
    for (idx, (a, b)) in trace_a.iter().zip(&trace_b).enumerate() {
        assert!(a.bit_eq(b), "trace[{idx}] {a:?} vs {b:?}");
    }
    assert_eq!(region_a, region_b);
}

/// The continuous solution in the form a textbook writes it, which is not the kernel's: the
/// distance left to `v`, straight at the rate and then `band * e^-t`.
fn textbook_response(block: &LimitSlewRate, y: f64, v: f64, h: f64) -> (f64, bool) {
    let distance = v - y;
    let rate = if distance > 0.0 {
        block.raising_slew_rate
    } else {
        block.falling_slew_rate
    };
    let band = rate * block.td;
    if distance.abs() <= band.abs() {
        return (v - distance * crate::math::exp(-h / block.td), false);
    }
    let at_rate = (distance - band) / rate;
    if h <= at_rate {
        (y + rate * h, false)
    } else {
        let left = band * crate::math::exp(-(h - at_rate) / block.td);
        (v - left, true)
    }
}

#[test]
fn limit_slew_rate_follows_the_continuous_solution_over_a_seeded_sweep() {
    let block = LimitSlewRate {
        raising_slew_rate: 0.75,
        falling_slew_rate: -1.25,
        td: 0.05,
        enable: true,
    };
    let mut region = init_region(&block);
    let mut seed = 0x0ce5_1eed_u64;
    let mut next = |mask: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        f64::from(((seed >> 32) & mask) as u32)
    };
    let (mut t, mut held, mut last) = (0.0, 0.0, 0.0);
    let (mut rising, mut falling, mut switched) = (0, 0, 0);
    for step in 0..512 {
        t += 0.001 + next(0xff) / 1270.0;
        // Every second input is near the last output, so that intervals reach the band and end in it.
        let u = if step % 2 == 0 {
            last + next(0x3ff) / 4096.0 - 0.125
        } else {
            next(0x3ff) / 102.3 - 5.0
        };
        let before = (step > 0).then(|| (f64::from_bits(region[0]), t - region.time()));
        let y = real(&tick(&block, &mut region, t, u));
        if let Some((prev, h)) = before {
            let (want, switches) = textbook_response(&block, prev, held, h);
            assert_near(y, want, larger(prev, held));
            switched += u32::from(switches);
            rising += u32::from(y == prev + block.raising_slew_rate * h);
            falling += u32::from(y == prev + block.falling_slew_rate * h);
            let slack = 1e-14;
            assert!(y - prev <= block.raising_slew_rate * h + slack);
            assert!(y - prev >= block.falling_slew_rate * h - slack);
        } else {
            assert_eq!(y.to_bits(), u.to_bits());
        }
        (held, last) = (u, y);
    }
    assert!(
        rising > 20 && falling > 20 && switched > 20,
        "the sweep must reach every region: {rising} {falling} {switched}"
    );
}
