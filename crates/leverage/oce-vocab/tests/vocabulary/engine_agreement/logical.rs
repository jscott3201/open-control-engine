//! Hand-derived HostTick traces for direct Logical classes. Inputs are boundary levels;
//! outputs are frame observations, not Modelica event iterations or downstream firings.

use oce_api::{ClassPortsError, class_ports};

use super::{
    Engine, Value, assert_boolean, assert_real, boolean, class_vocab, frame, loaded, one_block,
    real,
};

fn claim(path: &str, words: &str) {
    let class = class_vocab(path).expect("a Logical class");
    assert!(
        class.notes.iter().any(|n| n.text.contains(words)),
        "{path}: {words}"
    );
}

#[test]
fn mixed_inputs_swap_and_equal_inputs_rise_together() {
    // Columns: TF, FT, FF, TT, TF, TT. Include a handoff, simultaneous rises and
    // a second true input joining the first.
    for (path, words, expected) in [
        (
            "CDL.Logical.And",
            "u1 falls as u2 rises",
            [false, false, false, true, false, true],
        ),
        (
            "CDL.Logical.Or",
            "keeps y true",
            [true, true, false, true, true, true],
        ),
        (
            "CDL.Logical.Nand",
            "Only two true inputs make y false",
            [true, true, true, false, true, false],
        ),
        (
            "CDL.Logical.Nor",
            "Only two false inputs make y true",
            [false, false, true, false, false, false],
        ),
        (
            "CDL.Logical.Xor",
            "both rise together",
            [true, true, false, false, true, false],
        ),
    ] {
        claim(path, words);
        let mut gate = loaded(path, &[]);
        let pairs = [
            (true, false),
            (false, true),
            (false, false),
            (true, true),
            (true, false),
            (true, true),
        ];
        for (k, ((a, b), want)) in pairs.into_iter().zip(expected).enumerate() {
            let inputs = [("u1", boolean(a)), ("u2", boolean(b))];
            assert_boolean(&frame(&mut gate, k as f64, &inputs, "y"), want);
        }
    }
    claim("CDL.Logical.Not", "true on every frame");
    let mut invert = loaded("CDL.Logical.Not", &[]);
    for (k, (u, y)) in [(false, true), (false, true), (true, false), (true, false)]
        .into_iter()
        .enumerate()
    {
        assert_boolean(&frame(&mut invert, k as f64, &[("u", boolean(u))], "y"), y);
    }
}

#[test]
fn empty_vectors_agree_but_a_single_dissenting_element_separates_the_reducers() {
    claim("CDL.Logical.MultiAnd", "not vacuously true");
    claim("CDL.Logical.MultiOr", "last element");
    for (bits, all, any) in [
        (&[][..], false, false),
        (&[false], false, false),
        (&[true], true, true),
        (&[true, true, true], true, true),
        (&[true, true, false], false, true),
        (&[false, false, true], false, true),
        (&[false, false, false], false, false),
    ] {
        let params = [("nin", Value::Integer(bits.len() as i64))];
        let inputs: Vec<_> = ["u_1", "u_2", "u_3"]
            .into_iter()
            .zip(bits)
            .map(|(name, &bit)| (name, boolean(bit)))
            .collect();
        for (path, want) in [("CDL.Logical.MultiAnd", all), ("CDL.Logical.MultiOr", any)] {
            assert_boolean(&frame(&mut loaded(path, &params), 0.0, &inputs, "y"), want);
        }
    }
}

#[test]
fn the_selector_is_not_the_selected_value() {
    claim("CDL.Logical.Switch", "true selects u1, false selects u3");
    for (a, b, expected) in [
        (false, true, [false, true]),
        (true, false, [true, false]),
        (false, false, [false, false]),
        (true, true, [true, true]),
    ] {
        let mut switch = loaded("CDL.Logical.Switch", &[]);
        for (k, (select, want)) in [true, false].into_iter().zip(expected).enumerate() {
            let inputs = [
                ("u1", boolean(a)),
                ("u2", boolean(select)),
                ("u3", boolean(b)),
            ];
            assert_boolean(&frame(&mut switch, k as f64, &inputs, "y"), want);
        }
    }
}

#[test]
fn the_seed_is_the_first_previous_level_then_each_frame_supplies_the_next() {
    claim(
        "CDL.Logical.Edge",
        "rising pulse only if pre_u_start is false",
    );
    claim(
        "CDL.Logical.FallingEdge",
        "falling pulse only if pre_u_start is true",
    );
    claim("CDL.Logical.Change", "two consecutive true frames");
    // First frame: (seed, u, rise, fall, change). All four possibilities, then a
    // steady frame followed by a rise and fall on adjacent frames.
    for (seed, initial, rise, fall, change) in [
        (false, false, false, false, false),
        (false, true, true, false, true),
        (true, false, false, true, true),
        (true, true, false, false, false),
    ] {
        let params = [("pre_u_start", boolean(seed))];
        let mut up = loaded("CDL.Logical.Edge", &params);
        let mut down = loaded("CDL.Logical.FallingEdge", &params);
        let mut changed = loaded("CDL.Logical.Change", &params);
        let mut pre = loaded("CDL.Logical.Pre", &params);
        for (t, u, previous, rising, falling, either) in [
            (0.0, initial, seed, rise, fall, change),
            (1.0, initial, initial, false, false, false),
            (2.0, false, initial, false, initial, initial),
            (3.0, true, false, true, false, true),
            (4.0, false, true, false, true, true),
            (5.0, false, false, false, false, false),
        ] {
            let input = [("u", boolean(u))];
            assert_boolean(&frame(&mut pre, t, &input, "y"), previous);
            assert_boolean(&frame(&mut up, t, &input, "y"), rising);
            assert_boolean(&frame(&mut down, t, &input, "y"), falling);
            assert_boolean(&frame(&mut changed, t, &input, "y"), either);
        }
    }
}

#[test]
fn both_initial_levels_start_their_own_hold() {
    let params = [
        ("trueHoldDuration", real(2.0)),
        ("falseHoldDuration", real(1.0)),
    ];
    for (initial, expiry) in [(true, 2.0), (false, 1.0)] {
        let mut hold = loaded("CDL.Logical.TrueFalseHold", &params);
        for (t, u, y) in [
            (0.0, initial, initial),
            (0.5, !initial, initial),
            (expiry - 0.25, !initial, initial),
            (expiry, !initial, !initial),
            (expiry + 0.5, initial, !initial),
            (3.0, initial, initial),
        ] {
            assert_boolean(&frame(&mut hold, t, &[("u", boolean(u))], "y"), y);
        }
    }
}

#[test]
fn a_fall_preserves_the_toggle_and_clear_beats_a_rise() {
    claim("CDL.Logical.Toggle", "If clr rises with u, clear wins");
    let mut toggle = loaded("CDL.Logical.Toggle", &[]);
    for (k, (u, clr, y)) in [
        (true, false, true),
        (true, false, true),
        (false, false, true),
        (true, false, false),
        (false, false, false),
        (true, true, false),
        (true, false, false),
        (false, false, false),
        (true, false, true),
        (true, true, false),
    ]
    .into_iter()
    .enumerate()
    {
        let inputs = [("u", boolean(u)), ("clr", boolean(clr))];
        assert_boolean(&frame(&mut toggle, k as f64, &inputs, "y"), y);
    }
}

#[test]
fn only_the_accumulating_timer_keeps_the_threshold_while_idle() {
    claim("CDL.Logical.Timer", "A false frame clears passed");
    claim(
        "CDL.Logical.TimerAccumulating",
        "turning u off leaves passed true",
    );
    for output in ["passed", "y"] {
        let params = [("t", real(1.0))];
        let mut timer = loaded("CDL.Logical.Timer", &params);
        let mut acc = loaded("CDL.Logical.TimerAccumulating", &params);
        for (t, u, reset, elapsed, passed, total, latched) in [
            (0.0, true, false, 0.0, false, 0.0, false),
            (0.5, true, false, 0.5, false, 0.5, false),
            (1.0, true, false, 1.0, true, 1.0, true),
            // The half second that ends where u falls still counts.
            (1.5, false, false, 0.0, false, 1.5, true),
            (2.0, false, true, 0.0, false, 0.0, false),
            // A held reset does not clear each frame. Reach the threshold again
            // before releasing reset and giving it a fresh rise with u still high.
            (2.5, true, true, 0.0, false, 0.0, false),
            (3.0, true, true, 0.5, false, 0.5, false),
            (3.5, true, true, 1.0, true, 1.0, true),
            (4.0, true, false, 1.5, true, 1.5, true),
            (4.5, true, true, 2.0, true, 0.0, false),
        ] {
            let inputs = [("u", boolean(u)), ("reset", boolean(reset))];
            let plain = frame(&mut timer, t, &inputs[..1], output);
            let accumulated = frame(&mut acc, t, &inputs, output);
            if output == "passed" {
                assert_boolean(&plain, passed);
                assert_boolean(&accumulated, latched);
            } else {
                assert_real(&plain, elapsed);
                assert_real(&accumulated, total);
            }
        }
    }
}

#[test]
fn initial_mismatch_clears_only_after_two_seconds_of_agreement() {
    claim("CDL.Logical.Proof", "yLocFal clears at 4 s, not at 2 s");
    let params = [("debounce", real(2.0)), ("feedbackDelay", real(5.0))];
    for (command, alarm) in [(true, "yLocFal"), (false, "yLocTru")] {
        for output in ["yLocFal", "yLocTru"] {
            let mut proof = loaded("CDL.Logical.Proof", &params);
            for (t, measured, active) in [
                (0.0, !command, true),
                (1.0, !command, true),
                (2.0, command, true),
                (3.75, command, true),
                (4.0, command, false),
            ] {
                let inputs = [("u_s", boolean(command)), ("u_m", boolean(measured))];
                assert_boolean(
                    &frame(&mut proof, t, &inputs, output),
                    active && alarm == output,
                );
            }
        }
    }
}

#[test]
fn three_quarter_duty_excludes_the_falling_boundary_and_includes_the_next_start() {
    claim(
        "CDL.Logical.VariablePulse",
        "false at 3 s and true again at 4 s",
    );
    let params = [("period", real(4.0)), ("minTruFalHol", real(0.04))];
    let mut pulse = loaded("CDL.Logical.VariablePulse", &params);
    for (t, y) in [
        (0.0, true),
        (2.75, true),
        (3.0, false),
        (3.75, false),
        (4.0, true),
    ] {
        assert_boolean(&frame(&mut pulse, t, &[("u", real(0.75))], "y"), y);
    }
}

#[test]
fn a_period_below_the_hold_limit_is_replaced() {
    let pulse = "CDL.Logical.VariablePulse";
    claim(pulse, "the larger of period and 2.02 * minTruFalHol");
    claim(pulse, "also 0 or less, draws a warning with both periods");
    claim(
        pulse,
        "from 2 to 2.02 times minTruFalHol it is raised without one",
    );
    claim(pulse, "a load refuses a period below 1e-35 s");
    // A hold of 1 s gives a period of 2.02 s, or the given one where that is longer. Half of it is on.
    for (period, used, warns) in [
        (-1.0, 2.02, true),
        (0.0, 2.02, true),
        (1.0, 2.02, true),
        (2.0, 2.02, false),
        (2.01, 2.02, false),
        (2.03, 2.03, false),
        (3.0, 3.0, false),
    ] {
        let params = [("period", real(period)), ("minTruFalHol", real(1.0))];
        let mut engine = Engine::new();
        let (report, _) = engine
            .load_cxf(&one_block(pulse, &params, None))
            .expect("a given hold loads with any finite period");
        let replaced: Vec<_> = report
            .warnings
            .iter()
            .filter_map(|finding| finding.replaced())
            .map(|value| (value.given(), value.used()))
            .collect();
        let want = if warns { vec![(period, used)] } else { vec![] };
        assert_eq!(replaced, want, "period {period}");
        for (t, y) in [
            (0.0, true),
            (used / 2.0 - 0.002, true),
            (used / 2.0 + 0.002, false),
            (used - 0.002, false),
            (used + 0.002, true),
        ] {
            assert_boolean(&frame(&mut engine, t, &[("u", real(0.5))], "y"), y);
        }
    }
    // Left out, the hold follows the period, and has a minimum of its own.
    let smallest = 1e-35_f64;
    for period in [smallest, 1.0] {
        let _ = loaded(pulse, &[("period", real(period))]);
    }
    for period in [smallest.next_down(), 0.0, -1.0] {
        let params = [("period", real(period))];
        assert!(
            matches!(
                class_ports(pulse, &params),
                Err(ClassPortsError::InvalidParameters { .. })
            ),
            "{period}"
        );
    }
}
