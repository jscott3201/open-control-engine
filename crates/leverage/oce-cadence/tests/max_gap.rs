//! What a maximum gap accepts at construction, and what frames as sightings can and cannot show.

#[path = "support/rig.rs"]
#[allow(dead_code)] // Each test binary uses the part of the rig it needs.
mod rig;

use oce_api::MAX_FRAME_TIME_MAGNITUDE as LIMIT;
use oce_cadence::{Cadence, CadenceError, MaxGap, Reason};
use rig::Rig;

const NOT_FINITE: [f64; 3] = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

#[test]
fn a_start_is_a_time_the_engine_accepts() {
    for start in [0.0, -LIMIT, LIMIT] {
        assert!(MaxGap::frames(start, 60.0).is_ok(), "{start}");
        assert!(MaxGap::reported(start, 900.0).is_ok(), "{start}");
    }
    for start in NOT_FINITE
        .into_iter()
        .chain([LIMIT.next_up(), -LIMIT.next_up()])
    {
        let refused = Err(CadenceError::Start);
        assert_eq!(MaxGap::frames(start, 60.0), refused, "{start}");
        assert_eq!(MaxGap::frames_with_gap(start, 60.0, 90.0), refused);
        // The start is looked at first, whatever else is wrong.
        assert_eq!(MaxGap::frames_with_gap(start, -1.0, f64::NAN), refused);
        assert_eq!(MaxGap::reported(start, 900.0), refused, "{start}");
        assert_eq!(MaxGap::reported(start, 0.0), refused);
    }
}

#[test]
fn a_period_is_above_zero_and_within_the_limit() {
    for period in [f64::MIN_POSITIVE, 60.0, LIMIT] {
        assert!(MaxGap::frames(0.0, period).is_ok(), "{period}");
    }
    for period in NOT_FINITE
        .into_iter()
        .chain([0.0, -0.0, -60.0, LIMIT.next_up()])
    {
        assert_eq!(MaxGap::frames(0.0, period), Err(CadenceError::Period));
        let with_gap = MaxGap::frames_with_gap(0.0, period, f64::NAN);
        assert_eq!(with_gap, Err(CadenceError::Period), "{period}");
    }
}

#[test]
fn a_gap_between_frames_is_from_one_period_to_below_two() {
    for gap in [60.0, 90.0, 120.0_f64.next_down()] {
        assert!(MaxGap::frames_with_gap(0.0, 60.0, gap).is_ok(), "{gap}");
    }
    for gap in NOT_FINITE
        .into_iter()
        .chain([60.0_f64.next_down(), 120.0, 0.0, -90.0])
    {
        let refused = MaxGap::frames_with_gap(0.0, 60.0, gap);
        assert_eq!(refused, Err(CadenceError::Gap), "{gap}");
    }
    // The default is one and a half periods.
    assert_eq!(
        MaxGap::frames(0.0, 60.0),
        MaxGap::frames_with_gap(0.0, 60.0, 90.0)
    );
}

#[test]
fn a_gap_between_reported_sightings_is_above_zero_and_within_the_limit() {
    for gap in [f64::MIN_POSITIVE, 900.0, LIMIT] {
        assert!(MaxGap::reported(0.0, gap).is_ok(), "{gap}");
    }
    for gap in NOT_FINITE
        .into_iter()
        .chain([0.0, -0.0, -900.0, LIMIT.next_up()])
    {
        assert_eq!(MaxGap::reported(0.0, gap), Err(CadenceError::Gap), "{gap}");
    }
    assert_eq!(
        CadenceError::Gap.to_string(),
        "the maximum gap is outside its range"
    );
}

#[test]
fn the_first_frame_is_within_a_quarter_period_after_the_start() {
    for (first, continuous) in [(100.0, true), (115.0, true), (115.5, false)] {
        let mut rig = Rig::new(MaxGap::frames(100.0, 60.0).unwrap());
        let verdict = rig.verdict(first).unwrap();
        assert_eq!(verdict.continuous, continuous, "{first}");
        assert_eq!(verdict.margin, 115.0 - first);
        assert_eq!(verdict.missed, 0);
    }
    // A wider gap does not widen the first frame's allowance.
    let mut wide = Rig::new(MaxGap::frames_with_gap(100.0, 60.0, 110.0).unwrap());
    assert_eq!(wide.verdict(116.0).unwrap().reason, Reason::Missed);
}

#[test]
fn a_frame_reads_true_up_to_the_gap_after_the_one_before() {
    let mut rig = Rig::new(MaxGap::frames(0.0, 60.0).unwrap());
    assert_eq!(rig.run(&[0.0, 60.0, 150.0]), [true; 3]);
    let late = rig.verdict(240.5).unwrap();
    assert_eq!(
        (late.reason, late.missed, late.margin),
        (Reason::Missed, 0, -0.5)
    );
    // A dropped frame shows, and the frame after the late one reads true again.
    assert_eq!(rig.run(&[270.0, 330.0]), [false, true]);
}

#[test]
fn a_wider_gap_hides_a_drop_that_the_default_shows() {
    // The frame due at 120 is dropped, and the next one runs 5 s early.
    let times = [0.0, 65.0, 175.0];
    let mut wide = Rig::new(MaxGap::frames_with_gap(0.0, 60.0, 110.0).unwrap());
    assert_eq!(wide.run(&times), [true, true, true]);
    let mut default = Rig::new(MaxGap::frames(0.0, 60.0).unwrap());
    assert_eq!(default.run(&times), [true, true, false]);
}

#[test]
fn one_extra_frame_hides_two_drops_from_a_maximum_gap_and_not_from_a_cadence() {
    // The frames due at 120 and 180 are dropped; an extra one runs at 150.
    let times = [0.0, 60.0, 150.0, 240.0];
    let mut frames = Rig::new(MaxGap::frames(0.0, 60.0).unwrap());
    assert_eq!(frames.run(&times), [true; 4]);
    let mut cadence = Rig::new(Cadence::new(0.0, 60.0, 3.2e9).unwrap());
    assert_eq!(cadence.run(&times), [true, true, false, false]);
}

#[test]
fn too_coarse_a_clock_fails_open_under_a_maximum_gap_and_is_refused_by_a_cadence() {
    // One unit in the last place is 1 024 s here, so four dropped minutes vanish in rounding.
    let start = 2.0_f64.powi(62);
    let mut rig = Rig::new(MaxGap::frames(start, 60.0).unwrap());
    let after_four_drops = start + 300.0;
    assert_eq!(after_four_drops, start);
    assert_eq!(rig.run(&[start, after_four_drops]), [true, true]);
    let cadence = Cadence::new(start, 60.0, start * 2.0);
    assert_eq!(cadence, Err(CadenceError::Resolution));
}
