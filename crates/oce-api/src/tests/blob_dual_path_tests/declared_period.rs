//! The four callers over programs compiled for a declared frame period (issue #1314).

use super::drive;
use crate::FramePeriod;

/// The three fixtures with a moving window and one without, for a period the frames keep and one
/// they break: the shortest gaps are under a second. All four callers then warn in the same frames.
#[test]
fn a_program_compiled_for_a_declared_period_agrees_on_every_path() {
    for (name, windowed) in [
        ("multizone_vav_relief_fan", true),
        ("multizone_vav_return_fan_direct_pressure", true),
        ("multizone_vav_relief_fan_group", true),
        ("multizone_vav_freeze_protection", false),
    ] {
        for (seconds, breaks) in [(0.5, false), (60.0, true)] {
            let period = Some(FramePeriod::from_seconds(seconds).unwrap());
            let exercised = drive(name, period, None).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(exercised.words_changed, "{name}");
            assert_eq!(exercised.warned > 0, windowed && breaks, "{name} {seconds}");
        }
    }
}
