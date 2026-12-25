//! What a reset of `CDL.Reals.PIDWithReset` emits and stores, and what later frames make of it.
//! `pid_reset_tests.rs` holds when a reset happens.

use super::{assert_near, assert_trace_bits, drive_pid_with_reset, real, state};
use crate::PidWithReset;
use crate::pid::ControllerConfig;

#[test]
fn pid_with_reset_emits_the_reset_at_the_rising_frame_and_held_high_does_not_re_reset() {
    use oce_model::SimpleController::Pi;
    let block = PidWithReset {
        config: ControllerConfig {
            controller_type: Pi,
            k: 1.0,
            ti: 1.0,
            y_reset: 7.0,
            y_min: -100.0,
            y_max: 100.0,
            ..ControllerConfig::default()
        },
    };
    let steps = [
        (0.0, 2.0, 0.0, false),
        (1.0, 2.0, 0.0, true),
        (2.0, 2.0, 0.0, true),
        (3.0, 2.0, 0.0, false),
    ];
    let (trace, region) = drive_pid_with_reset(&block, &steps);
    // The rising trigger at t = 1 replaces the integral of the first interval by 7 - P = 5 and
    // emits 2 + 5 = 7. Held high at t = 2 it does not reset again: the interval from the event
    // added 2, so 2 + 7 = 9, and 11 at t = 3.
    assert_trace_bits(&trace, &[2.0, 7.0, 9.0, 11.0].map(f64::to_bits));
    assert_eq!(region[0], 9.0f64.to_bits());
    assert_eq!(region[1], 2.0f64.to_bits(), "the held error");
    assert_eq!(region[2], 0, "trigger low is stored after the final tick");
}

#[test]
fn pid_with_reset_uses_the_advanced_filter_state_and_leaves_it_alone() {
    use oce_model::SimpleController::Pid as PidMode;
    let block = PidWithReset {
        config: ControllerConfig {
            controller_type: PidMode,
            k: 1.0,
            ti: 1.0,
            td: 1.0,
            nd: 1.0,
            y_reset: 5.0,
            y_min: -100.0,
            y_max: 100.0,
            ..ControllerConfig::default()
        },
    };
    // Between the limits: the filter follows an error of 3 from its seed 1 over the first second,
    // so xD = 3 - 2/e at the reset, not the 1 it had before.
    let steps = [
        (0.0, 1.0, 0.0, false),
        (0.0, 3.0, 0.0, false),
        (1.0, 2.0, 0.0, true),
        (2.0, 2.0, 0.0, true),
        (3.0, 2.0, 0.0, false),
    ];
    let (trace, region) = drive_pid_with_reset(&block, &steps);
    let e1 = core::f64::consts::E.recip();
    // The frame at t = 1 emits y_reset whatever D is there: xI = 5 - (2 + (2 - 3 + 2/e)).
    assert_trace_bits(&trace[..3], &[1.0, 5.0, 5.0].map(f64::to_bits));
    let after_reset = 4.0 - 2.0 * e1;
    // From there D = (2/e - 1) e^-t decays and the integral gains 2 a second. A reset from the
    // state before the advance (D = 1, xI = 2) would show 6 + (2/e - 1)/e at t = 2.
    let d2 = (2.0 * e1 - 1.0) * e1;
    assert_near(real(&trace[3]), 2.0 + d2 + (after_reset + 2.0), 8.0);
    assert_near(real(&trace[4]), 2.0 + d2 * e1 + (after_reset + 4.0), 8.0);
    assert_near(state(&region, 0), after_reset + 4.0, 8.0);
    assert_near(state(&region, 1), 2.0 - d2 * e1, 2.0);
    assert_eq!(region[2], 2.0f64.to_bits(), "the held error");
    assert_eq!(region[3], 0, "trigger low is stored after the final tick");
}

#[test]
fn pid_with_reset_to_the_largest_double_stays_there() {
    use oce_model::SimpleController::Pi;
    let block = PidWithReset {
        config: ControllerConfig {
            controller_type: Pi,
            k: 1.0,
            ti: 1.0,
            y_reset: f64::MAX,
            y_min: -f64::MAX,
            y_max: f64::MAX,
            ..ControllerConfig::default()
        },
    };
    let steps = [
        (0.0, 1.0, 0.0, false),
        (1.0, 1.0, 0.0, true),
        (2.0, 1.0, 0.0, false),
    ];
    let (trace, region) = drive_pid_with_reset(&block, &steps);
    // The rising frame computes xI = MAX - 1 = MAX and emits 1 + MAX = MAX; one more second adds 1.
    assert_trace_bits(&trace, &[1.0, f64::MAX, f64::MAX].map(f64::to_bits));
    assert_eq!(region[0], f64::MAX.to_bits());
}

#[test]
fn pid_with_reset_non_finite_reset_parameter_path_is_pinned() {
    use oce_model::SimpleController::Pi;

    // The load refuses such a parameter; a block constructed around it does not panic, and stores
    // the canonical NaN.
    fn block(y_reset: f64) -> PidWithReset {
        PidWithReset {
            config: ControllerConfig {
                controller_type: Pi,
                k: 1.0,
                ti: 1.0,
                y_reset,
                y_min: -100.0,
                y_max: 100.0,
                ..ControllerConfig::default()
            },
        }
    }
    let steps = [
        (0.0, 1.0, 0.0, false),
        (1.0, 1.0, 0.0, true),
        (2.0, 1.0, 0.0, false),
    ];
    const NAN: u64 = 0x7ff8_0000_0000_0000;
    for nan in [NAN, 0xfff8_0000_0000_0000] {
        let block = block(f64::from_bits(nan));
        let (trace, region) = drive_pid_with_reset(&block, &steps[..2]);
        assert_trace_bits(&trace, &[1.0f64.to_bits(), NAN]);
        assert_eq!(region[0], NAN);
    }
    // An infinite integral shows the limit at its own frame, and is a NaN after an interval.
    let (trace, region) = drive_pid_with_reset(&block(f64::INFINITY), &steps[..2]);
    assert_trace_bits(&trace, &[1.0f64.to_bits(), 100.0f64.to_bits()]);
    assert_eq!(region[0], f64::INFINITY.to_bits());
    let (trace, region) = drive_pid_with_reset(&block(f64::INFINITY), &steps);
    assert_trace_bits(&trace[2..], &[NAN]);
    assert_eq!(region[0], NAN);
}
