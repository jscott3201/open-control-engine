//! What a PID shows where one of its own terms, or its integral, is beyond the double range
//! (`docs/design/pid-held-input-step.md` §5), with the frames a host would send to get out.
//!
//! These are the values of reference execution. What checked execution refuses, and with which
//! receipt, is in `oce-graph`'s `checked_held_inputs` tests.

use oce_model::SimpleController;

use super::{assert_near, assert_trace_bits, drive_pid, init_region, pid_inputs, pid_reset_inputs};
use super::{real, state, tick};
use crate::held_input::{derivative_term, proportional_term};
use crate::pid::{ControllerConfig, MIN_PARAM};
use crate::{Pid, PidWithReset};

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;

fn config(controller_type: SimpleController) -> ControllerConfig {
    ControllerConfig {
        controller_type,
        ..ControllerConfig::default()
    }
}

#[test]
fn the_output_forms_its_terms_as_the_step_does() {
    // Where a partial product is out of range and the term is not. The gain k*Td over Td/Nd, and
    // the plain difference, both lose these.
    assert_eq!(derivative_term(1e200, 1e200, 1e-300, 0.0), 1e100);
    assert_eq!(derivative_term(1e-13, 1e-13, 1e308, -1e308), 2e282);
    assert_eq!(derivative_term(1e-13, 1e-13, -1e308, 1e308), -2e282);
    // Beyond the range the term is the infinity of its sign, and a NaN stays one.
    assert_eq!(derivative_term(1.0, 10.0, 1e308, 0.0), f64::INFINITY);
    assert_eq!(derivative_term(1.0, 10.0, -1e308, 1e308), f64::NEG_INFINITY);
    assert_eq!(proportional_term(10.0, -1e308), f64::NEG_INFINITY);
    assert!(proportional_term(1.0, f64::NAN).is_nan());
    assert!(derivative_term(1.0, 10.0, f64::NAN, 0.0).is_nan());
    assert!(derivative_term(1.0, 10.0, 0.0, f64::NAN).is_nan());
    // Ordinary terms are the products taken from the left, bit for bit.
    for (k, nd, e, x_d) in [
        (0.37, 10.0, 0.1, 0.7),
        (1.5, 4.0, -2.3, 1.1),
        (3.0, 7.0, 0.0, -0.0),
    ] {
        assert_eq!(proportional_term(k, e).to_bits(), (k * e).to_bits());
        assert_eq!(
            derivative_term(k, nd, e, x_d).to_bits(),
            (k * nd * (e - x_d)).to_bits()
        );
    }
}

#[test]
fn a_term_of_a_nan_is_a_nan_at_every_gain_and_one_of_an_infinity_is_infinite() {
    let (nan, inf) = (f64::NAN, f64::INFINITY);
    // From the least gain a load admits to products of the parameters beyond the range.
    for k in [MIN_PARAM, 1.0, 1e200, f64::MAX] {
        assert!(proportional_term(k, nan).is_nan(), "{k:e}");
        assert_eq!(proportional_term(k, -inf), -inf, "{k:e}");
        for nd in [MIN_PARAM, 10.0, 4e307, 1e308, f64::MAX] {
            for (e, x_d) in [
                (nan, 0.5),
                (0.5, nan),
                (-nan, inf),
                (inf, inf),
                (-inf, -inf),
            ] {
                let y_d = derivative_term(k, nd, e, x_d);
                assert!(y_d.is_nan(), "{k:e} {nd:e} {e:e} {x_d:e}: {y_d:e}");
            }
            for (e, x_d, y_d) in [(inf, 0.5, inf), (0.5, inf, -inf), (-inf, inf, -inf)] {
                assert_eq!(derivative_term(k, nd, e, x_d), y_d, "{k:e} {nd:e}");
            }
        }
    }
}

#[test]
fn a_nan_filter_state_shows_as_a_nan_where_the_gain_is_beyond_the_range() {
    // 2*k*Nd = 2e308. In PD mode the derivative term alone carries the NaN of the filter state: no
    // integral stands beside it, and an infinite term would show as a limit, an ordinary value.
    for nd in [10.0, 1e308] {
        let block = Pid {
            config: ControllerConfig {
                nd,
                ..config(SimpleController::Pd)
            },
        };
        let steps = [
            (0.0, 0.5, 0.0),
            (1.0, f64::NAN, 0.0),
            (2.0, 0.5, 0.0),
            (3.0, 0.5, 0.0),
        ];
        let (trace, region) = drive_pid(&block, &steps);
        let want = [
            0.5f64.to_bits(),
            CANONICAL_NAN,
            CANONICAL_NAN,
            CANONICAL_NAN,
        ];
        assert_trace_bits(&trace, &want);
        assert_eq!(region[0], CANONICAL_NAN);
    }
}

#[test]
fn a_term_beyond_the_range_gives_a_limit_at_its_frame_and_a_nan_after_it() {
    // Rule R of the note: k*e = 1e309. The first frame that shows a NaN is the one after.
    let block = Pid {
        config: ControllerConfig {
            k: 10.0,
            ..config(SimpleController::Pi)
        },
    };
    let steps = [
        (0.0, 0.01, 0.0),
        (1.0, 1e308, 0.0),
        (2.0, 0.01, 0.0),
        (3.0, 0.01, 0.0),
    ];
    let (trace, region) = drive_pid(&block, &steps);
    assert_eq!(real(&trace[1]), 1.0);
    assert_trace_bits(&trace[2..], &[CANONICAL_NAN; 2]);
    assert_eq!(region[0], CANONICAL_NAN);
    // Replaced at the same time, it leaves no trace.
    let mended = [steps[0], steps[1], (1.0, 0.01, 0.0), steps[2]];
    let plain = [steps[0], (1.0, 0.01, 0.0), steps[2]];
    assert_eq!(drive_pid(&block, &mended).1, drive_pid(&block, &plain).1);
}

#[test]
fn a_reset_clears_the_nan_of_an_overflowed_term_once_the_frame_has_ordinary_terms() {
    // PID mode with k*Nd = 1e300 and a filter time constant of 0.01 s: an error of 1e10 makes the
    // derivative term 1e310, the integral a NaN, and the filter state 1e10.
    let block = PidWithReset {
        config: ControllerConfig {
            nd: 1e300,
            td: 1e298,
            y_reset: 0.5,
            ..config(SimpleController::Pid)
        },
    };
    let mut region = init_region(&block);
    let mut frame = |t: f64, e: f64, trigger: bool| {
        let y = tick(&block, &pid_reset_inputs(e, 0.0, trigger), &mut region, t);
        (real(&y), state(&region, 0), state(&region, 1))
    };
    frame(0.0, 0.0, false);
    assert_eq!(frame(1.0, 1e10, false).0, 1.0);
    // Back at 0 the derivative term is -1e310 at first: a reset at that frame cannot help.
    let (y, x_i, x_d) = frame(2.0, 0.0, true);
    assert!(y.is_nan() && x_i == f64::INFINITY);
    assert_eq!(x_d, 1e10);
    // A second of the ordinary error is a hundred filter time constants. Then it does.
    assert!(frame(3.0, 0.0, false).0.is_nan());
    let (y, _, x_d) = frame(40.0, 0.0, false);
    assert!(y.is_nan());
    assert_eq!(x_d, 0.0);
    let (y, x_i, _) = frame(41.0, 0.0, true);
    assert_eq!((y, x_i), (0.5, 0.5));
}

#[test]
fn an_integral_beyond_the_range_is_infinite_shows_its_limit_and_is_a_nan_after_that() {
    // At the limit the integral relaxes toward 1 - k*e + k*Ni*e, which is 1e309 for Ni = 1e10 and
    // e = 1e299, with Ti*Ni = 5e9 s. After three of them the state is past the largest double.
    let block = PidWithReset {
        config: ControllerConfig {
            ni: 1e10,
            y_reset: 0.5,
            ..config(SimpleController::Pi)
        },
    };
    let mut region = init_region(&block);
    let mut frame = |t: f64, e: f64, trigger: bool| {
        let y = tick(&block, &pid_reset_inputs(e, 0.0, trigger), &mut region, t);
        (real(&y), state(&region, 0))
    };
    frame(0.0, 1e299, false);
    // After 5e8 s, a tenth of Ti*Ni, xI is (1e309 - 1e299) (1 - e^-0.1).
    let (y, x_i) = frame(5e8, 1e299, false);
    assert_eq!(y, 1.0);
    let settled = 1e10 - 1.0;
    assert_near(x_i / 1e299, settled * 0.095_162_581_964_040_43, settled);
    let (y, x_i) = frame(1.5e10, 0.0, false);
    assert_eq!((y, x_i), (1.0, f64::INFINITY));
    let (y, x_i) = frame(1.6e10, 0.0, false);
    assert!(y.is_nan() && x_i.is_nan());
    // The reset clears it: PI mode has no other state.
    let (y, x_i) = frame(1.7e10, 0.0, true);
    assert_eq!((y, x_i), (0.5, 0.5));
}

#[test]
fn limits_and_states_near_the_end_of_the_range_do_not_disturb_an_ordinary_answer() {
    // The difference of the two limits overflows, and so does the excess over the lower one.
    let block = Pid {
        config: ControllerConfig {
            y_min: -1.7e308,
            y_max: 1.7e308,
            xi_start: 1.5e308,
            ti: 1.0,
            ..config(SimpleController::Pi)
        },
    };
    let steps = [(0.0, -1e307, 0.0), (1.0, -1e307, 0.0), (2.0, 0.0, 0.0)];
    let (trace, _) = drive_pid(&block, &steps);
    assert_near(real(&trace[0]), 1.4e308, 1.4e308);
    assert_near(real(&trace[1]), 1.3e308, 1.4e308);
    assert_near(real(&trace[2]), 1.3e308, 1.4e308);
    let mut region = init_region(&block);
    let y = tick(&block, &pid_inputs(0.0, 0.0), &mut region, 0.0);
    assert_eq!(real(&y), 1.5e308);
}
