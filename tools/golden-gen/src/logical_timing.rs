//! The timing recurrences of the `logical.rs` goldens: `Timer`'s `passed` latch,
//! `TimerAccumulating`, `TrueDelay`, `TrueFalseHold` and `TrueHoldWithReset`, each over a whole
//! trace.
//!
//! Each is written from the class's source in its own arithmetic form (an entry time where the
//! engine sums a timer), never from `oce-blocks`, and decides its dwell under the dwell-expiry
//! rule restated in `dwell.rs`. `logical_timing_tests.rs` drives each on a clock that cannot
//! hold its instants.

use crate::dwell::dwell_reached;
use crate::oracle::Sample;

fn b(x: bool) -> Sample {
    Sample::Boolean(x)
}
fn r(x: f64) -> Sample {
    Sample::Real(x)
}

pub(crate) fn timer_accumulating_reference(
    time: &[f64],
    u: &[bool],
    reset: &[bool],
    threshold: f64,
) -> (Vec<Sample>, Vec<Sample>) {
    assert_eq!(time.len(), u.len(), "TimerAccumulating u length");
    assert_eq!(time.len(), reset.len(), "TimerAccumulating reset length");

    let mut entry_time = time[0];
    let mut y_acc = 0.0_f64;
    let mut passed = threshold <= 0.0;
    let mut pre_u = false;
    let mut pre_reset = false;
    let mut pre_y = 0.0_f64;
    let mut y = Vec::with_capacity(time.len());
    let mut passed_samples = Vec::with_capacity(time.len());

    for k in 0..time.len() {
        let reset_rising = reset[k] && !pre_reset;
        let u_rising = u[k] && !pre_u;
        if reset_rising {
            entry_time = time[k];
            passed = threshold <= 0.0;
            y_acc = 0.0;
        } else if u_rising {
            entry_time = time[k];
            passed = dwell_reached(y_acc, threshold, threshold, time[k]);
        } else if u[k] && dwell_reached(time[k], threshold + entry_time - y_acc, threshold, time[k])
        {
            passed = true;
        } else if !u[k] {
            y_acc = pre_y;
        }

        let yk = if u[k] {
            y_acc + time[k] - entry_time
        } else {
            y_acc
        };
        y.push(r(yk));
        passed_samples.push(b(passed));
        pre_y = yk;
        pre_u = u[k];
        pre_reset = reset[k];
    }

    (y, passed_samples)
}

/// Upstream Buildings `Logical/Timer.mo` `passed` latch: `initial equation pre(passed) = t <= 0`;
/// `when u` re-arms it to `t <= 0`; `elsewhen (u and time >= t + pre(entryTime))` sets it true;
/// `elsewhen not u` clears it; no clause fires without an edge, so the latch otherwise holds.
/// The threshold crossing is decided under the dwell-expiry rule at frame time `t` (`dwell.rs`).
pub(crate) fn timer_passed_latch(
    pre_passed: bool,
    u: bool,
    pre_u: bool,
    y: f64,
    threshold: f64,
    t: f64,
) -> bool {
    if u && !pre_u {
        threshold <= 0.0
    } else if u && dwell_reached(y, threshold, threshold, t) {
        true
    } else if !u && pre_u {
        false
    } else {
        pre_passed
    }
}

/// `TrueDelay` from the entry time: `y = u and (t - entryTime >= delayTime)`, the comparison
/// under the dwell-expiry rule (`dwell.rs`); a falling `u` passes at once.
pub(crate) fn true_delay_reference(t: &[f64], u: &[bool], delay: f64) -> Vec<Sample> {
    let mut entry: Option<f64> = None; // time of most recent rising edge
    let mut pre_u = false;
    let mut y = Vec::new();
    for k in 0..t.len() {
        if u[k] && !pre_u {
            entry = Some(t[k]);
        }
        let yk = if u[k] {
            match entry {
                Some(e) => dwell_reached(t[k] - e, delay, delay, t[k]),
                None => false,
            }
        } else {
            false
        };
        y.push(b(yk));
        pre_u = u[k];
    }
    y
}

/// `TrueFalseHold` from the time of the last output change: `y` starts following `u` at the
/// first instant; while `t - tHold` is short of the dwell of the current `y` the output is
/// frozen, and once the dwell has expired (under the dwell-expiry rule, `dwell.rs`) it follows.
pub(crate) fn true_false_hold_reference(
    t: &[f64],
    u: &[bool],
    true_hold: f64,
    false_hold: f64,
) -> Vec<Sample> {
    let mut y_state = u[0];
    let mut t_hold = t[0];
    let mut y = Vec::new();
    for k in 0..t.len() {
        if k == 0 {
            y.push(b(y_state));
            continue;
        }
        let dwell = if y_state { true_hold } else { false_hold };
        if dwell_reached(t[k] - t_hold, dwell, dwell, t[k]) {
            // dwell expired: output may follow u
            if u[k] != y_state {
                y_state = u[k];
                t_hold = t[k];
            }
        }
        y.push(b(y_state));
    }
    y
}

/// `TrueHoldWithReset` from the start of the hold window: a rising `u` holds `y` true while
/// `t - tHold < duration` and the hold has not expired under the dwell-expiry rule (`dwell.rs`;
/// the strict comparison is kept beside it so a NaN elapsed time still releases); `clr` forces
/// false.
pub(crate) fn true_hold_with_reset_reference(
    t: &[f64],
    u: &[bool],
    clr: &[bool],
    duration: f64,
) -> Vec<Sample> {
    let mut pre_u = false;
    let mut t_hold: Option<f64> = None; // start of current hold window
    let mut y = Vec::new();
    for k in 0..t.len() {
        let rising = u[k] && !pre_u;
        if rising {
            t_hold = Some(t[k]);
        }
        let yk = if clr[k] {
            t_hold = None;
            false
        } else {
            let within = match t_hold {
                Some(h) => {
                    let elapsed = t[k] - h;
                    elapsed < duration && !dwell_reached(elapsed, duration, duration, t[k])
                }
                None => false,
            };
            within || u[k]
        };
        y.push(b(yk));
        pre_u = u[k];
    }
    y
}
