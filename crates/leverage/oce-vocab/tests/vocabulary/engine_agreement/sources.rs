//! Model-time sources. Compare typed samples to explicit schedules, including missed edges.
use super::{ROOT, Value, boolean, complete, frame, loaded, real};
use Value::Integer as int;
use oce_api::{ClassPortsError, RuntimeWarningCode, class_ports, enumeration_types};

fn refused(path: &str, params: &[(&str, Value)]) {
    assert!(
        matches!(
            class_ports(path, params),
            Err(ClassPortsError::InvalidParameters { .. })
        ),
        "{path}: {params:?}"
    );
}

fn samples(path: &str, params: &[(&str, Value)], port: &str, cases: &[(f64, Value)]) {
    let mut engine = loaded(path, params);
    for (t, want) in cases {
        let got = frame(&mut engine, *t, &[], port);
        assert!(
            got.bit_eq(want),
            "{path} at {t}: {got:?}, expected {want:?}"
        );
    }
}

#[test]
fn constants_require_a_typed_value_and_ignore_elapsed_time() {
    for (path, values) in [
        ("CDL.Reals.Sources.Constant", [real(-2.75), real(-0.)]),
        (
            "CDL.Integers.Sources.Constant",
            [int(-7), int(9_007_199_254_740_993)],
        ),
        (
            "CDL.Logical.Sources.Constant",
            [boolean(true), boolean(false)],
        ),
    ] {
        refused(path, &[]);
        for k in values {
            samples(path, &[("k", k.clone())], "y", &[(0., k.clone()), (13., k)]);
        }
    }
}

#[test]
fn civil_seconds_include_negative_starts_and_fractions() {
    samples(
        "CDL.Reals.Sources.CivilTime",
        &[],
        "y",
        &[
            (-2., real(-2.)),
            (0., real(0.)),
            (1.25, real(1.25)),
            (86401., real(86401.)),
        ],
    );
}

#[test]
fn the_reference_year_and_offset_locate_leap_day() {
    let path = "CDL.Reals.Sources.CalendarTime";
    let class = enumeration_types()
        .find(|e| e.class_path == "CDL.Types.ZeroTime")
        .unwrap()
        .id
        .unwrap();
    let epoch = Value::Enum { class, ordinal: 14 }; // NY2020
    for offset in [0., 3600.] {
        let mut engine = loaded(path, &[("zerTim", epoch.clone()), ("offset", real(offset))]);
        for (day, month, date, weekday) in [(0., 1, 1, 3), (59., 2, 29, 6), (60., 3, 1, 7)] {
            let result = complete(&mut engine, day * 86400. - offset, &[]);
            assert_eq!(result.outputs().len(), 6);
            for (port, want) in [
                ("year", int(2020)),
                ("month", int(month)),
                ("day", int(date)),
                ("hour", int(0)),
                ("minute", real(0.)),
                ("weekDay", int(weekday)),
            ] {
                let (_, got) = result
                    .outputs()
                    .iter()
                    .find(|(id, _)| *id == format!("{ROOT}.{port}Out"))
                    .unwrap();
                assert!(got.bit_eq(&want), "{port} at day {day}: {got:?}");
            }
        }
    }
}

#[test]
fn falling_ramps_stop_at_the_offset_plus_height() {
    let path = "CDL.Reals.Sources.Ramp";
    let mut params = [
        ("offset", real(5.)),
        ("height", real(-6.)),
        ("startTime", real(1.)),
        ("duration", real(2.)),
    ];
    samples(
        path,
        &params,
        "y",
        &[
            (0., real(5.)),
            (1., real(5.)),
            (2., real(2.)),
            (3., real(-1.)),
            (4., real(-1.)),
        ],
    );
    params[3].1 = real(0.);
    refused(path, &params);
}

#[test]
fn phase_applies_only_from_the_sine_start() {
    let path = "CDL.Reals.Sources.Sin";
    let params = [
        ("amplitude", real(3.)),
        ("offset", real(1.)),
        ("freqHz", real(0.25)),
        ("startTime", real(1.)),
        ("phase", real(std::f64::consts::FRAC_PI_2)),
    ];
    samples(
        path,
        &params[..4],
        "y",
        &[
            (0., real(1.)),
            (1., real(1.)),
            (2., real(4.)),
            (4., real(-2.)),
        ],
    );
    samples(
        path,
        &params,
        "y",
        &[(0., real(1.)), (1., real(4.)), (3., real(-2.))],
    );
}

#[test]
fn shifted_pulses_add_signed_amplitude_during_the_true_interval() {
    for (path, levels, on, off) in [
        (
            "CDL.Logical.Sources.Pulse",
            vec![],
            boolean(true),
            boolean(false),
        ),
        (
            "CDL.Integers.Sources.Pulse",
            vec![("amplitude", int(-3)), ("offset", int(2))],
            int(-1),
            int(2),
        ),
        (
            "CDL.Reals.Sources.Pulse",
            vec![("amplitude", real(-3.)), ("offset", real(2.5))],
            real(-0.5),
            real(2.5),
        ),
    ] {
        let mut params = vec![
            ("period", real(4.)),
            ("width", real(0.5)),
            ("shift", real(1.)),
        ];
        params.extend(levels);
        samples(
            path,
            &params,
            "y",
            &[
                (0., off.clone()),
                (1., on.clone()),
                (2., on.clone()),
                (3., off.clone()),
                (4., off),
                (5., on.clone()),
            ],
        );
        params[1].1 = real(1.);
        samples(path, &params, "y", &[(0., on.clone()), (3., on)]);
        params[1].1 = real(0.);
        refused(path, &params);
    }
}

#[test]
fn missed_samples_collapse_to_one_trigger_and_warn() {
    let path = "CDL.Logical.Sources.SampleTrigger";
    let mut engine = loaded(path, &[("period", real(2.)), ("shift", real(1.))]);
    for (t, y) in [
        (0., false),
        (1., true),
        (2., false),
        (7.5, true),
        (8., false),
        (9., true),
        (15.5, true),
        (16., false),
    ] {
        let result = complete(&mut engine, t, &[]);
        assert!(result.outputs()[0].1.bit_eq(&boolean(y)));
        let warnings = result.diagnostics();
        assert_eq!(warnings.len(), usize::from(t == 7.5));
        if t == 7.5 {
            assert_eq!(warnings[0].code, RuntimeWarningCode::SampleTriggerSpan);
        }
    }
    refused(path, &[("period", real(0.))]);
}

#[test]
fn real_tables_interpolate_between_knots_and_repeat() {
    let path = "CDL.Reals.Sources.TimeTable";
    let params = [
        ("table_1_1", real(0.)),
        ("table_1_2", real(3.)),
        ("table_2_1", real(2.)),
        ("table_2_2", real(7.)),
        ("table_3_1", real(4.)),
        ("table_3_2", real(5.)),
    ];
    samples(
        path,
        &params,
        "y_1",
        &[
            (0., real(3.)),
            (1., real(5.)),
            (2., real(7.)),
            (3., real(6.)),
            (5., real(5.)),
        ],
    );
    refused(path, &params[..5]);
}

#[test]
fn periodic_steps_switch_at_the_knot_and_wrap_at_the_period() {
    for (path, a, b, first, second) in [
        ("CDL.Integers.Sources.TimeTable", -7., 4., int(-7), int(4)),
        (
            "CDL.Logical.Sources.TimeTable",
            1.,
            0.,
            boolean(true),
            boolean(false),
        ),
    ] {
        let mut params = [
            ("table_1_1", real(0.)),
            ("table_1_2", real(a)),
            ("table_2_1", real(2.)),
            ("table_2_2", real(b)),
            ("period", real(4.)),
        ];
        samples(
            path,
            &params,
            "y_1",
            &[
                (0., first.clone()),
                (1., first.clone()),
                (2., second.clone()),
                (3., second),
                (4., first.clone()),
                (5., first),
            ],
        );
        refused(path, &params[..4]);
        params[4].1 = real(2.);
        refused(path, &params);
    }
}
