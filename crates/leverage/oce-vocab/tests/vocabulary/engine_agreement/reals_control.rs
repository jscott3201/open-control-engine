//! Real control traces. Times are host seconds; levels are boundary inputs, not pulse sources.
use super::reals_arithmetic::{expression, numeric_refusal};
use super::{Engine, Value, assert_boolean, assert_real, boolean, complete, frame, loaded, real};
use oce_api::{ClassPortsError, NumericKind, RuntimeWarningCode, class_ports};

fn reject(path: &str, params: &[(&str, Value)]) {
    assert!(
        matches!(
            class_ports(path, params),
            Err(ClassPortsError::InvalidParameters { .. })
        ),
        "{path}: {params:?}"
    );
}
fn signal(engine: &mut Engine, t: f64, u: f64, y: f64) {
    assert_real(&frame(engine, t, &[("u", real(u))], "y"), y);
}
/// `want` is an exact answer that holds a decay, rounded; the engine rounds a few times on the way.
fn assert_rounds_to(got: &Value, want: f64) {
    let Value::Real(got) = got else {
        panic!("{got:?} is not a Real");
    };
    assert!(
        (got - want).abs() <= 4. * f64::EPSILON * want.abs(),
        "got {got}, want {want}"
    );
}

#[test]
fn limits_clip_only_outside_and_refuse_inversion() {
    let path = "CDL.Reals.Limiter";
    let mut engine = loaded(path, &[("uMin", real(0.)), ("uMax", real(2.))]);
    for (i, (u, y)) in [(-1., 0.), (-0., -0.), (1., 1.), (2., 2.), (3., 2.)]
        .into_iter()
        .enumerate()
    {
        signal(&mut engine, i as f64, u, y);
    }
    reject(path, &[("uMin", real(2.)), ("uMax", real(0.))]);
}

#[test]
fn line_gates_limit_the_argument_even_for_a_falling_line() {
    let path = "CDL.Reals.Line";
    let inputs = |x2, u| {
        [
            ("x1", real(1.)),
            ("f1", real(8.)),
            ("x2", real(x2)),
            ("f2", real(4.)),
            ("u", real(u)),
        ]
    };
    for (below, above, left, right) in [
        (true, true, 8., 4.),
        (true, false, 8., 2.),
        (false, true, 10., 4.),
        (false, false, 10., 2.),
    ] {
        let mut line = loaded(
            path,
            &[
                ("limitBelow", boolean(below)),
                ("limitAbove", boolean(above)),
            ],
        );
        for (u, y) in [(0., left), (1., 8.), (2., 6.), (3., 4.), (4., right)] {
            assert_real(&frame(&mut line, u, &inputs(3., u), "y"), y);
        }
        numeric_refusal(
            &mut line,
            path,
            5.,
            &inputs(1., 2.),
            NumericKind::NegativeInfinity,
            expression("slope"),
        );
    }
}

#[test]
fn threshold_memory_moves_only_the_release_boundary() {
    for (path, sign) in [
        ("CDL.Reals.GreaterThreshold", 1.),
        ("CDL.Reals.LessThreshold", -1.),
    ] {
        for h in [0., 2.] {
            let mut engine = loaded(path, &[("t", real(5.)), ("h", real(h))]);
            for (i, (gap, y)) in [
                (0., false),
                (1., true),
                (0., h > 0.),
                (-1., h > 0.),
                (-2., false),
                (-1., false),
            ]
            .into_iter()
            .enumerate()
            {
                assert_boolean(
                    &frame(&mut engine, i as f64, &[("u", real(5. + sign * gap))], "y"),
                    y,
                );
            }
        }
        // The pinned have_hysteresis gate starts at 1e-10. Below it the pinned block compares
        // with 5 alone, whatever the output was, and so does the engine.
        for (h, held) in [
            (5e-11, false),
            (1e-10_f64.next_down(), false),
            (1e-10, true),
        ] {
            let mut small = loaded(path, &[("t", real(5.)), ("h", real(h))]);
            for (t, u, y) in [(0., 5. + sign, true), (1., 5., held)] {
                assert_boolean(&frame(&mut small, t, &[("u", real(u))], "y"), y);
            }
        }
    }
}

#[test]
fn the_comparisons_refuse_a_hysteresis_below_the_minimum_of_their_source() {
    for path in [
        "CDL.Reals.Greater",
        "CDL.Reals.GreaterThreshold",
        "CDL.Reals.Less",
        "CDL.Reals.LessThreshold",
    ] {
        for h in [0., -0., 5e-324, 2.] {
            let _ = loaded(path, &[("h", real(h))]);
        }
        for h in [-5e-324, -5e-11, -1.] {
            reject(path, &[("h", real(h))]);
        }
    }
}

#[test]
fn both_band_endpoints_retain_the_previous_level() {
    let path = "CDL.Reals.Hysteresis";
    for seed in [false, true] {
        let mut engine = loaded(
            path,
            &[
                ("uLow", real(3.)),
                ("uHigh", real(5.)),
                ("pre_y_start", boolean(seed)),
            ],
        );
        for (i, (u, y)) in [
            (5., seed),
            (3., seed),
            (6., true),
            (5., true),
            (3., true),
            (2., false),
            (5., false),
        ]
        .into_iter()
        .enumerate()
        {
            assert_boolean(&frame(&mut engine, i as f64, &[("u", real(u))], "y"), y);
        }
    }
    reject(path, &[("uLow", real(5.)), ("uHigh", real(3.))]);
}

#[test]
fn the_middle_input_selects_without_comparing_values() {
    let mut engine = loaded("CDL.Reals.Switch", &[]);
    for (i, (a, b, c, y)) in [
        (-4., true, 9., -4.),
        (-4., false, 9., 9.),
        (9., true, -4., 9.),
        (9., false, -4., -4.),
    ]
    .into_iter()
    .enumerate()
    {
        assert_real(
            &frame(
                &mut engine,
                i as f64,
                &[("u1", real(a)), ("u2", boolean(b)), ("u3", real(c))],
                "y",
            ),
            y,
        );
    }
}

#[test]
fn integrator_resets_on_a_later_rise_and_skips_the_event_step() {
    let mut engine = loaded(
        "CDL.Reals.IntegratorWithReset",
        &[("k", real(2.)), ("y_start", real(3.))],
    );
    // Half a second at u = 4 adds four. The rise after the long gap
    // discards that gap, and each half second after it adds another four.
    for (t, trigger, reset, y) in [
        (20., true, 9., 3.),
        (20.5, true, 9., 7.),
        (21., false, 9., 11.),
        (24., true, 5., 5.),
        (24.5, true, 8., 9.),
        (25., true, 8., 13.),
        (26., false, 8., 21.),
        (27., true, -2., -2.),
    ] {
        assert_real(
            &frame(
                &mut engine,
                t,
                &[
                    ("u", real(4.)),
                    ("trigger", boolean(trigger)),
                    ("y_reset_in", real(reset)),
                ],
                "y",
            ),
            y,
        );
    }
}

#[test]
fn live_derivative_inputs_seed_then_filter_and_warn_once() {
    let path = "CDL.Reals.Derivative";
    let mut engine = loaded(path, &[("y_start", real(0.))]);
    // x starts at 3 and holds the frame before, so the step to 5 leaves it there at t = 11. Each
    // second after that leaves 1/e of the distance of 2.
    for (t, k, u, y) in [
        (10., 2., 3., 0.),
        (11., 2., 5., 4.),
        (12., 2., 5., 1.4715177646857693),
        (13., -2., 5., -0.5413411329464508),
        (60., 2., 5., 0.),
    ] {
        assert_rounds_to(
            &frame(
                &mut engine,
                t,
                &[("k", real(k)), ("T", real(1.)), ("u", real(u))],
                "y",
            ),
            y,
        );
    }
    let mut floored = loaded(path, &[]);
    for (t, warn) in [(1., true), (2., false)] {
        let result = complete(
            &mut floored,
            t,
            &[("k", real(1.)), ("T", real(0.)), ("u", real(3.))],
        );
        assert_real(&result.outputs()[0].1, 0.);
        assert_eq!(result.diagnostics().len(), usize::from(warn));
        if warn {
            assert_eq!(
                result.diagnostics()[0].code,
                RuntimeWarningCode::DerivativeTimeConstantClamped
            );
        }
    }
}

fn rates() -> [(&'static str, Value); 3] {
    [
        ("raisingSlewRate", real(2.)),
        ("fallingSlewRate", real(-1.)),
        ("Td", real(1.)),
    ]
}

#[test]
fn slew_moves_toward_the_input_of_the_frame_before() {
    let path = "CDL.Reals.LimitSlewRate";
    let mut engine = loaded(path, &rates());
    for (t, u, y) in [
        (15., 10., 10.),
        // The rise to 20 shows from the next frame on: 2 per second until 2 below it.
        (16., 20., 10.),
        (17., 20., 12.),
        (20., 20., 18.),
        // Inside that band the rest decays with Td: 20 - 2/e.
        (21., 0., 19.264241117657115),
        (22., 0., 18.264241117657115),
        (100., 0., 0.),
    ] {
        assert_rounds_to(&frame(&mut engine, t, &[("u", real(u))], "y"), y);
    }
    for (enabled, at_the_step, one_second_later) in [(true, 0., 2.), (false, 10., 10.)] {
        let mut params = rates().to_vec();
        params.push(("enable", boolean(enabled)));
        let mut step = loaded(path, &params);
        signal(&mut step, 0., 0., 0.);
        signal(&mut step, 1., 10., at_the_step);
        signal(&mut step, 2., 10., one_second_later);
    }
    // With room for a rise of 10 the rate cap cannot mask the filter. One time constant leaves
    // 1/e of the distance, down to the smallest one the source declares.
    for td in [1e-15, 1e-14, 1e-13] {
        let mut filter = loaded(path, &[("raisingSlewRate", real(1e16)), ("Td", real(td))]);
        signal(&mut filter, 0., 0., 0.);
        signal(&mut filter, td, 1., 0.);
        assert_rounds_to(
            &frame(&mut filter, 2. * td, &[("u", real(1.))], "y"),
            0.6321205588285577,
        );
    }
    reject(path, &[("enable", boolean(false))]);
}

#[test]
fn the_slew_classes_refuse_a_value_outside_the_limits_of_their_source() {
    for path in ["CDL.Reals.LimitSlewRate", "CDL.Reals.Ramp"] {
        let limits = [
            ("raisingSlewRate", real(1e-37)),
            ("fallingSlewRate", real(-1e-37)),
            ("Td", real(1e-15)),
        ];
        let _ = loaded(path, &limits);
        for raising in [-2., 0., 9.9e-38] {
            reject(path, &[("raisingSlewRate", real(raising))]);
        }
        for (name, value) in [
            ("fallingSlewRate", 1.),
            ("fallingSlewRate", 0.),
            ("fallingSlewRate", -9.9e-38),
            ("Td", -1.),
            ("Td", 0.),
            ("Td", 9.9e-16),
        ] {
            reject(path, &[("raisingSlewRate", real(2.)), (name, real(value))]);
        }
    }
}

#[test]
fn activation_reseeds_from_the_current_input() {
    let path = "CDL.Reals.Ramp";
    let mut engine = loaded(path, &rates());
    for (t, u, active, y) in [
        (10., 0., false, 0.),
        (11., -5., false, -5.),
        (12., 10., true, 10.),
        // From the rise on, y moves toward the u of the frame before.
        (12.5, 20., true, 10.),
        (13., -10., true, 11.),
        (14., -10., true, 10.),
        (14.5, 0., false, 0.),
        (15., -5., true, -5.),
    ] {
        assert_real(
            &frame(
                &mut engine,
                t,
                &[("active", boolean(active)), ("u", real(u))],
                "y",
            ),
            y,
        );
    }
}

#[test]
fn windows_start_at_the_first_frame_and_weight_elapsed_time() {
    let path = "CDL.Reals.MovingAverage";
    for start in [0., 100.] {
        let mut engine = loaded(path, &[("delta", real(2.))]);
        // Each input lasts until the next frame. Area at 2 s: 0.5*9 + 1.5*4 =
        // 10.5. At 3 s the retained portion is one second at 4, then one at 8.
        for (elapsed, u, y) in [
            (0., 9., 0.),
            (0.5, 4., 4.5 / 0.501),
            (2., 8., 5.25),
            (3., -2., 6.),
        ] {
            signal(&mut engine, start + elapsed, u, y);
        }
    }
    // Both lookups precede the first checkpoint, so unit input gives area t.
    // Only the second frame time is close enough for the full-window divisor.
    for (t, divisor) in [(1.999999995, 1.999999995 + 0.001), (1.999999999, 2.)] {
        let mut engine = loaded(path, &[("delta", real(2.))]);
        signal(&mut engine, 0., 1., 0.);
        signal(&mut engine, t, 1., t / divisor);
    }
    // The shortest window that the source declares, at its half and at its end.
    let mut engine = loaded(path, &[("delta", real(1e-5))]);
    signal(&mut engine, 0., 1., 0.);
    signal(&mut engine, 5e-6, 1., 5e-6 / (5e-6 + 0.001));
    signal(&mut engine, 1e-5, 1., 1.);
    for delta in [1e-5_f64.next_down(), 1e-6, 0.] {
        reject(path, &[("delta", real(delta))]);
    }
}

#[test]
fn direction_range_and_saturation_are_distinct() {
    let path = "CDL.Reals.PID";
    for (reverse, lower, gap, want) in [
        (true, 0., 2., 0.5),
        (false, -1., 2., -0.5),
        (false, 0., 2., 0.),
        (true, 0., 8., 1.),
        (false, 0., -2., 0.5),
    ] {
        let mut engine = loaded(
            path,
            &[
                ("k", real(1.)),
                ("r", real(4.)),
                ("reverseActing", boolean(reverse)),
                ("yMin", real(lower)),
                ("yMax", real(1.)),
            ],
        );
        assert_real(
            &frame(
                &mut engine,
                10.,
                &[("u_s", real(3. + gap)), ("u_m", real(3.))],
                "y",
            ),
            want,
        );
    }
    reject(path, &[("r", real(0.))]);
}

#[test]
fn pi_reset_targets_the_total_and_rearms_after_release() {
    let mut engine = loaded(
        "CDL.Reals.PIDWithReset",
        &[("k", real(1.)), ("Ti", real(2.)), ("y_reset", real(0.75))],
    );
    // A zero error exposes the I term, which holds the errors of the frames before: 0.5 adds
    // 0.25 a second, also after the reset at 13 and despite the held trigger, and 0.25 adds
    // 0.125.
    for (t, trigger, gap, y) in [
        (10., true, 0.5, 0.5),
        (11., false, 0., 0.25),
        (13., true, 0.5, 0.75),
        (14., true, 0., 0.5),
        (15., true, 0.25, 0.75),
        (16., false, 0., 0.625),
        (17., true, 0., 0.75),
    ] {
        assert_real(
            &frame(
                &mut engine,
                t,
                &[
                    ("u_s", real(gap)),
                    ("u_m", real(0.)),
                    ("trigger", boolean(trigger)),
                ],
                "y",
            ),
            y,
        );
    }
}
