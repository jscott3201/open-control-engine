//! The debug check of a previous-time word against the frame driver's clock (issue #1164).

use super::{PREV_T_UNSET, check_driver_clock};
use crate::{Ctx, NoopDiagnostics};

fn driven(t: f64, initial: bool, step: f64) -> Ctx<'static> {
    Ctx::new(t, &NoopDiagnostics)
        .with_initial(initial)
        .with_step(step)
}

#[test]
fn a_word_that_agrees_with_the_drivers_clock_passes() {
    check_driver_clock(&driven(4.0, true, 0.0), PREV_T_UNSET);
    check_driver_clock(&driven(4.0, false, 1.5), 2.5f64.to_bits());
    // A repeated time, and a negative zero after a positive one.
    check_driver_clock(&driven(4.0, false, 0.0), 4.0f64.to_bits());
    check_driver_clock(&driven(-0.0, false, -0.0 - 0.0), 0.0f64.to_bits());
}

#[test]
fn a_context_with_no_supplied_step_is_not_checked() {
    let direct = Ctx::new(4.0, &NoopDiagnostics);
    assert_eq!(direct.step().to_bits(), 0.0f64.to_bits());
    assert_eq!(direct.skipped().to_bits(), 0.0f64.to_bits());
    check_driver_clock(&direct, PREV_T_UNSET);
    check_driver_clock(&direct, 1.0f64.to_bits());
}

#[test]
fn the_context_reports_the_step_and_skipped_total_it_was_given() {
    let ctx = driven(4.0, false, 1.5).with_skipped(0.25);
    assert_eq!(ctx.step().to_bits(), 1.5f64.to_bits());
    assert_eq!(ctx.skipped().to_bits(), 0.25f64.to_bits());
    assert_eq!(
        ctx.for_block(oce_model::BlockId(3)).step().to_bits(),
        1.5f64.to_bits()
    );
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "driver's initial flag disagree")]
fn an_unset_word_at_a_later_frame_trips_the_check() {
    check_driver_clock(&driven(4.0, false, 0.0), PREV_T_UNSET);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "driver's initial flag disagree")]
fn a_set_word_at_the_initial_frame_trips_the_check() {
    check_driver_clock(&driven(4.0, true, 0.0), 2.5f64.to_bits());
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "driver's step disagree")]
fn a_step_from_another_previous_time_trips_the_check() {
    check_driver_clock(&driven(4.0, false, 1.0), 2.5f64.to_bits());
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "driver's step disagree")]
fn a_zero_step_of_the_other_sign_trips_the_check() {
    // The comparison is of bits: `4.0 - 4.0` is `+0.0`.
    check_driver_clock(&driven(4.0, false, -0.0), 4.0f64.to_bits());
}
