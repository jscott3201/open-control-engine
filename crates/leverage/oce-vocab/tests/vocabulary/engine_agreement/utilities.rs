//! Warning sinks and observation-dependent solar events.
use super::{ROOT, Value, assert_boolean, assert_real, boolean, complete, loaded, real};
use oce_api::{ClassPortsError, RuntimeWarningCode, class_ports};

#[test]
fn a_false_level_warns_on_every_frame_without_an_output() {
    let path = "CDL.Utilities.Assert";
    assert!(matches!(
        class_ports(path, &[]),
        Err(ClassPortsError::InvalidParameters { .. })
    ));
    let message = "Expected true";
    let mut engine = loaded(path, &[("message", Value::String(message.into()))]);
    for (t, u) in [(0., true), (1., false), (2., false), (3., true)] {
        let result = complete(&mut engine, t, &[("u", boolean(u))]);
        assert!(result.outputs().is_empty());
        assert_eq!(result.diagnostics().len(), usize::from(!u));
        if !u {
            let warning = &result.diagnostics()[0];
            assert_eq!(warning.code, RuntimeWarningCode::AssertConditionFalse);
            assert_eq!(warning.message, message);
        }
    }
}

#[test]
fn the_observation_cadence_changes_the_next_event() {
    let path = "CDL.Utilities.SunRiseSet";
    let params = [("lat", real(0.)), ("lon", real(0.)), ("timZon", real(0.))];
    assert!(matches!(
        class_ports(path, &params[..2]),
        Err(ClassPortsError::InvalidParameters { .. })
    ));
    // Independent #1090 replay, same location and final time. Only the
    // second trace observes the crossed sunset before the day rolls over.
    for (extra, expected) in [
        (false, 237_869.737_396_170_5),
        (true, 151_469.737_090_976_27),
    ] {
        let mut engine = loaded(path, &params);
        for t in [0., 43200., 86399., 86400.] {
            if !extra && t == 86399. {
                continue;
            }
            let result = complete(&mut engine, t, &[]);
            assert!(result.diagnostics().is_empty());
            assert_eq!(result.outputs().len(), 3);
            let output = |port: &str| {
                &result
                    .outputs()
                    .iter()
                    .find(|(id, _)| *id == format!("{ROOT}.{port}Out"))
                    .unwrap()
                    .1
            };
            let (Value::Real(rise), Value::Real(set)) =
                (output("nextSunRise"), output("nextSunSet"))
            else {
                panic!("Real event times")
            };
            assert_boolean(output("sunUp"), t == 43200.);
            assert!(*rise > t && *set > t);
            if t == 43200. {
                assert!(*set < 86400. && set < rise);
            } else {
                assert!(rise < set);
            }
            if t == 0. {
                assert!(*rise < 43200. && *set > 43200.);
            }
            if t == 86400. {
                assert_real(output("nextSunSet"), expected);
            }
        }
    }
}
