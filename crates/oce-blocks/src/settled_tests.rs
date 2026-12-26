//! Tests for the settled-value rule (issue #800, design note `docs/design/pulse-event-inputs.md`):
//! the formula itself, and every consumer class with every `(w(k-1), v(k), s(k))` combination at
//! a later frame and every `(v, w, s)` at the initial frame. Expectations are hand-derived from
//! section 1.4 of the note: at a later frame an event input fires iff
//! `(v(k) and not w(k-1)) or (not v(k) and s(k))`. At the initial frame the graph passes the cone
//! at initialisation `i` (pulses at their frame value, samples false) in the declared input's
//! place (decision 3 as revised on 2026-11-22): a when-only class fires iff `s and not i`, and
//! `Latch`/`Toggle` run their initial equations on `i`, then their `when` on that rise.

use oce_model::{ParamTable, Value};

use super::settled::{Fire, Settled, fire};
use super::{Block, Ctx, NoopDiagnostics, lookup};

const COMBOS: [(bool, bool, bool); 8] = [
    (false, false, false),
    (false, false, true),
    (false, true, false),
    (false, true, true),
    (true, false, false),
    (true, false, true),
    (true, true, false),
    (true, true, true),
];

#[test]
fn the_formula_rises_from_before_to_during_or_from_during_to_settled() {
    for (prev_w, v, s) in COMBOS {
        let x = Settled { v, w: false, s };
        let got = fire(false, prev_w, x);
        assert_eq!(
            got,
            Fire {
                first: v && !prev_w,
                second: !v && s,
            },
            "w(k-1) {prev_w}, v {v}, s {s}"
        );
        // Never both: three values rise at most once.
        assert!(!(got.first && got.second));
    }
}

#[test]
fn at_the_initial_frame_the_input_goes_from_initialisation_to_w_to_settled() {
    // `v` here is the cone at initialisation `i`, which the graph passes at the initial frame.
    for (i, w, s) in COMBOS {
        for prev_w in [false, true] {
            let got = fire(true, prev_w, Settled { v: i, w, s });
            assert_eq!(
                got,
                Fire {
                    first: w && !i,
                    second: s && !w,
                },
                "i {i}, w {w}, s {s}"
            );
            assert!(!(got.first && got.second), "at most one step rises");
        }
    }
}

#[test]
fn without_settled_values_the_rule_is_the_rising_edge() {
    // No hidden inputs: `w = s = v`, so the formula is `v and not prev`, and the initial frame
    // never fires.
    for (prev, v) in [(false, false), (false, true), (true, false), (true, true)] {
        let x = super::settled::settled_input(&[Value::Boolean(v)], 0, 1, 0);
        assert_eq!(x, Settled { v, w: v, s: v });
        assert_eq!(fire(false, prev, x).any(), v && !prev);
        assert!(!fire(true, prev, x).any());
    }
}

fn make(class: &str, params: &[(&str, Value)]) -> Box<dyn Block> {
    let table = ParamTable {
        values: params
            .iter()
            .map(|(n, v)| (std::sync::Arc::from(*n), v.clone()))
            .collect(),
    };
    (lookup(class).unwrap_or_else(|| panic!("{class}")).make)(&table)
}

/// One frame, the four passes in the evaluator's order, with `initial` marking the frame driver's
/// first frame, which the advance skips. Every trace here is on a 1 s clock, so a later frame's
/// step is 1 s.
fn frame(
    block: &dyn Block,
    region: &mut [u64],
    t: f64,
    initial: bool,
    inputs: &[Value],
) -> Vec<Value> {
    let diag = NoopDiagnostics;
    let cx = Ctx::new(t, &diag)
        .with_initial(initial)
        .with_step(if initial { 0.0 } else { 1.0 });
    if !initial {
        block.advance_state(&cx, region);
    }
    let mut out = Vec::new();
    block.emit_from_state(&cx, inputs, region, &mut |_, v| out.push(v));
    block.update_state(&cx, inputs, region);
    block.commit_state(&cx, inputs, region);
    out
}

/// A consumer class under test: how to build it, its declared inputs at a frame given the
/// settled input's frame value `v` (every other input fixed), and whether its frame-1 outputs
/// show an event.
struct Consumer {
    class: &'static str,
    params: Vec<(&'static str, Value)>,
    inputs: fn(bool, usize) -> Vec<Value>,
    fired: fn(&[Value]) -> bool,
    /// Settled inputs other than the one under test (their hidden pair is `(v, v)`).
    others: usize,
    /// The slot of the input under test among the block's settled inputs.
    slot: usize,
}

fn real(v: &Value) -> f64 {
    match v {
        Value::Real(x) => *x,
        Value::Integer(n) => *n as f64,
        Value::Boolean(b) => f64::from(u8::from(*b)),
        other => panic!("{other:?}"),
    }
}

fn consumers() -> Vec<Consumer> {
    use Value::{Boolean as B, Integer as I, Real as R};
    vec![
        Consumer {
            class: "CDL.Integers.OnCounter",
            params: vec![("y_start", I(0))],
            inputs: |v, _k| vec![B(v), B(false)],
            fired: |o| real(&o[0]) == 1.0,
            others: 1,
            slot: 0,
        },
        Consumer {
            class: "CDL.Integers.OnCounter",
            params: vec![("y_start", I(5))],
            inputs: |v, _k| vec![B(false), B(v)],
            // A reset event sets the count to `y_start`; without one it stays at 5 too, so read
            // the reset through a count that has moved: see `on_counter_reset_*` below.
            fired: |_| false,
            others: 1,
            slot: 1,
        },
        Consumer {
            class: "CDL.Discrete.TriggeredSampler",
            params: vec![("y_start", R(7.0))],
            inputs: |v, _k| vec![R(3.0), B(v)],
            fired: |o| real(&o[0]) == 3.0,
            others: 0,
            slot: 0,
        },
        Consumer {
            class: "CDL.Discrete.TriggeredMax",
            params: vec![],
            // `u = -5` at frame 0 (so `y = -5`): an event at frame 1 gives `max(-5, |u|) = 5`.
            inputs: |v, _k| vec![R(if v { 5.0 } else { -5.0 }), B(v)],
            fired: |o| real(&o[0]) == 5.0,
            others: 0,
            slot: 0,
        },
        Consumer {
            class: "CDL.Discrete.TriggeredMovingMean",
            params: vec![("n", I(2))],
            // `u = 1` at frame 0, 3 at frame 1: an event there gives the mean (1 + 3) / 2.
            inputs: |v, k| vec![R(if k == 0 { 1.0 } else { 3.0 }), B(v)],
            fired: |o| real(&o[0]) == 2.0,
            others: 0,
            slot: 0,
        },
        Consumer {
            class: "CDL.Reals.IntegratorWithReset",
            params: vec![("k", R(1.0)), ("y_start", R(0.0))],
            inputs: |v, _k| vec![R(0.0), R(9.0), B(v)],
            fired: |o| real(&o[0]) == 9.0,
            others: 0,
            slot: 0,
        },
        Consumer {
            class: "CDL.Reals.PIDWithReset",
            params: vec![
                (
                    "controllerType",
                    // PI (ordinal 2), as `state_contract.rs` builds it.
                    Value::Enum {
                        class: oce_model::EnumClassId::SIMPLE_CONTROLLER,
                        ordinal: 2,
                    },
                ),
                ("k", R(1.0)),
                ("Ti", R(1e20)),
                ("xi_start", R(0.0)),
                ("y_reset", R(0.5)),
            ],
            inputs: |v, _k| vec![R(1.0), R(0.0), B(v)],
            fired: |o| real(&o[0]) == 0.5,
            others: 0,
            slot: 0,
        },
        Consumer {
            class: "CDL.Logical.Latch",
            params: vec![],
            inputs: |v, _k| vec![B(v), B(false)],
            fired: |o| real(&o[0]) == 1.0,
            others: 1,
            slot: 0,
        },
        Consumer {
            class: "CDL.Logical.Toggle",
            params: vec![],
            inputs: |v, _k| vec![B(v), B(false)],
            fired: |o| real(&o[0]) == 1.0,
            others: 1,
            slot: 0,
        },
        Consumer {
            class: "CDL.Logical.TimerAccumulating",
            params: vec![("t", R(100.0))],
            inputs: |v, _k| vec![B(true), B(v)],
            fired: |o| real(&o[0]) == 0.0,
            others: 0,
            slot: 0,
        },
    ]
}

/// The block's inputs with the hidden `w`, `s` pairs: the input under test gets `(w, s)`, the
/// other settled inputs `(v, v)` of their declared values.
fn with_hidden(c: &Consumer, declared: Vec<Value>, w: bool, s: bool) -> Vec<Value> {
    let block = make(c.class, &c.params);
    let settled = block.settled_event_inputs().to_vec();
    assert_eq!(settled.len(), c.others + 1, "{}", c.class);
    let mut inputs = declared.clone();
    for (slot, &port) in settled.iter().enumerate() {
        if slot == c.slot {
            inputs.push(Value::Boolean(w));
            inputs.push(Value::Boolean(s));
        } else {
            inputs.push(declared[port].clone());
            inputs.push(declared[port].clone());
        }
    }
    inputs
}

#[test]
fn every_consumer_fires_by_the_formula_at_a_later_frame_for_all_eight_combinations() {
    for c in consumers() {
        if c.class == "CDL.Integers.OnCounter" && c.slot == 1 {
            continue;
        }
        for (prev_w, v, s) in COMBOS {
            let block = make(c.class, &c.params);
            let mut region = vec![0u64; block.state_len()];
            block.init_state(&mut region, &ParamTable::default());
            // Frame 0: everything false, nothing fires. Frame 1: `v = s = false`, `w = prev_w`,
            // nothing fires and `prev_w` becomes the stored word. Frame 2 is the case.
            let zero = with_hidden(&c, (c.inputs)(false, 0), false, false);
            frame(block.as_ref(), &mut region, 0.0, true, &zero);
            let one = with_hidden(&c, (c.inputs)(false, 1), prev_w, false);
            frame(block.as_ref(), &mut region, 1.0, false, &one);
            let two = with_hidden(&c, (c.inputs)(v, 2), false, s);
            let out = frame(block.as_ref(), &mut region, 2.0, false, &two);
            let want = (v && !prev_w) || (!v && s);
            assert_eq!(
                (c.fired)(&out),
                want,
                "{}: w(k-1) {prev_w}, v {v}, s {s}: {out:?}",
                c.class
            );
        }
    }
}

#[test]
fn at_the_initial_frame_classes_fire_on_i_to_w_or_w_to_s() {
    for c in consumers() {
        if c.class == "CDL.Integers.OnCounter" && c.slot == 1 {
            continue;
        }
        for (i, w, s) in COMBOS {
            let block = make(c.class, &c.params);
            let mut region = vec![0u64; block.state_len()];
            block.init_state(&mut region, &ParamTable::default());
            let inputs = with_hidden(&c, (c.inputs)(i, 0), w, s);
            let out = frame(block.as_ref(), &mut region, 0.0, true, &inputs);
            match c.class {
                // `when {initial(), trigger}` samples at the initial frame whatever the trigger.
                "CDL.Discrete.TriggeredMovingMean" => assert_eq!(real(&out[0]), 1.0),
                // `initial equation y = u`, then `max(pre(y), abs(u))` on a sample instant.
                "CDL.Discrete.TriggeredMax" => {
                    let u: f64 = if i { 5.0 } else { -5.0 };
                    let fires = (w && !i) || (s && !w);
                    let want = if fires { u.abs() } else { u };
                    assert_eq!(real(&out[0]), want, "i {i}, w {w}, s {s}");
                }
                // The reset's assignments equal the initial values (`y = 0`, `passed = t <= 0`):
                // an event at the initial frame cannot show in the outputs, in Modelica either.
                "CDL.Logical.TimerAccumulating" => assert_eq!(real(&out[0]), 0.0),
                // `Latch` (clr false): `y = u_i`, then `y = u` at each rise: `i or w or s`.
                // `Toggle`: `y = u_i`, then toggled at each rise.
                _ => {
                    let want = match c.class {
                        "CDL.Logical.Latch" => i || w || s,
                        "CDL.Logical.Toggle" => i ^ (w && !i) ^ (s && !w),
                        _ => (w && !i) || (s && !w),
                    };
                    assert_eq!((c.fired)(&out), want, "{}: i {i}, w {w}, s {s}", c.class);
                }
            }
        }
    }
}

#[test]
fn the_stored_word_is_w_whatever_the_frame_value() {
    // A direct pulse: `w = s = false` while `v` is true on two consecutive frames. Both fire.
    for c in consumers() {
        if (c.class == "CDL.Integers.OnCounter" && c.slot == 1) || c.class.contains("Moving") {
            continue;
        }
        let block = make(c.class, &c.params);
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        frame(
            block.as_ref(),
            &mut region,
            0.0,
            true,
            &with_hidden(&c, (c.inputs)(false, 0), false, false),
        );
        let pulse = with_hidden(&c, (c.inputs)(true, 1), false, false);
        let first = frame(block.as_ref(), &mut region, 1.0, false, &pulse);
        assert!((c.fired)(&first), "{}: the first pulse", c.class);
        // A second consecutive pulse fires again (Toggle back, counter 2, ...): read it through
        // the class's own effect where `fired` cannot tell.
        let second = frame(block.as_ref(), &mut region, 2.0, false, &pulse);
        match c.class {
            "CDL.Integers.OnCounter" => assert_eq!(real(&second[0]), 2.0),
            "CDL.Logical.Toggle" => assert_eq!(real(&second[0]), 0.0),
            _ => assert!((c.fired)(&second), "{}: the second pulse", c.class),
        }
    }
}

#[test]
fn on_counter_assigns_with_reset_s_value_in_the_iteration_that_fired() {
    use Value::{Boolean as B, Integer as I};
    let block = make("CDL.Integers.OnCounter", &[("y_start", I(5))]);
    let mut region = vec![0u64; block.state_len()];
    block.init_state(&mut region, &ParamTable::default());
    // Frame 0: nothing. Frame 1: trigger fires in the first iteration (count 6).
    frame(
        block.as_ref(),
        &mut region,
        0.0,
        true,
        &[B(false), B(false)],
    );
    let out = frame(
        block.as_ref(),
        &mut region,
        1.0,
        false,
        &[B(true), B(false), B(false), B(false), B(false), B(false)],
    );
    assert_eq!(real(&out[0]), 6.0);
    // Frame 2: the trigger pulses in the first iteration (`pre(y) + 1` with reset false there),
    // then `reset = Not(pulse)` rises in the second (reset true): 7, then `y_start`.
    let out = frame(
        block.as_ref(),
        &mut region,
        2.0,
        false,
        &[B(true), B(false), B(false), B(false), B(true), B(true)],
    );
    assert_eq!(real(&out[0]), 5.0);
    // Frame 3: the reset level held (`w = s = v = true`): no event, the count stays.
    let out = frame(
        block.as_ref(),
        &mut region,
        3.0,
        false,
        &[B(false), B(true), B(false), B(false), B(true), B(true)],
    );
    assert_eq!(real(&out[0]), 5.0);
}

#[test]
fn moving_mean_samples_twice_at_the_initial_frame_on_a_sample_instant_only() {
    use Value::{Boolean as B, Integer as I, Real as R};
    let block = make("CDL.Discrete.TriggeredMovingMean", &[("n", I(3))]);
    // A sample instant at the start (`i = w = false`, `s = true`): `initial()` and the rise, then
    // one sample of 3.5 at frame 1: (2.5 + 2.5 + 3.5) / 3, as OpenModelica gives.
    let mut region = vec![0u64; block.state_len()];
    block.init_state(&mut region, &ParamTable::default());
    frame(
        block.as_ref(),
        &mut region,
        0.0,
        true,
        &[R(2.5), B(false), B(false), B(true)],
    );
    let out = frame(
        block.as_ref(),
        &mut region,
        1.0,
        false,
        &[R(3.5), B(true), B(false), B(true)],
    );
    assert_eq!(real(&out[0]), (2.5 + 2.5 + 3.5) / 3.0);
    // A `Change` true from the start (its initialisation pulse: `i = true`, `w = s = false`) and
    // an off-grid start (the sample leaf false at frame 0) sample once: (2.5 + 3.5) / 2.
    for frame0 in [
        [R(2.5), B(true), B(false), B(false)],
        [R(2.5), B(false), B(false), B(false)],
    ] {
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        frame(block.as_ref(), &mut region, 0.0, true, &frame0);
        let out = frame(
            block.as_ref(),
            &mut region,
            1.0,
            false,
            &[R(3.5), B(true), B(false), B(true)],
        );
        assert_eq!(real(&out[0]), (2.5 + 3.5) / 2.0, "{frame0:?}");
    }
}

#[test]
fn on_counter_stores_reset_s_w_and_a_second_consecutive_reset_pulse_fires() {
    use Value::{Boolean as B, Integer as I};
    let block = make("CDL.Integers.OnCounter", &[("y_start", I(5))]);
    let mut region = vec![0u64; block.state_len()];
    block.init_state(&mut region, &ParamTable::default());
    // Inputs: trigger, reset, then trigger's (w, s) and reset's (w, s).
    frame(
        block.as_ref(),
        &mut region,
        0.0,
        true,
        &[B(false), B(false)],
    );
    // Frame 1: a reset pulse fires in the first iteration (5), and `trigger = Not(pulse)` rises
    // in the second (reset settled false): 6.
    let out = frame(
        block.as_ref(),
        &mut region,
        1.0,
        false,
        &[B(false), B(true), B(true), B(true), B(false), B(false)],
    );
    assert_eq!(real(&out[0]), 6.0);
    // Frame 2: the reset pulses again on the next frame (its stored `w` is false): back to 5.
    let out = frame(
        block.as_ref(),
        &mut region,
        2.0,
        false,
        &[B(true), B(true), B(true), B(true), B(false), B(false)],
    );
    assert_eq!(real(&out[0]), 5.0);
}

/// `Latch.mo` and `Toggle.mo` at a later frame, written from their text: the inputs go
/// `before -> v -> s` (`u`'s before is `prev_u`, `clr`'s is `prev_clr`), and in each step the
/// `when {clr, u}` of `Latch` (`y = not clr and u` when either rises) or the `when`/`elsewhen`
/// chain of `Toggle` (`u` rising with `clr` false toggles; else `clr` rising clears; a falling
/// `u` keeps `pre(y)`) runs on that step's values.
fn modelica_latch_toggle(toggle: bool, u: [bool; 3], clr: [bool; 3], held: bool) -> bool {
    let mut y = held;
    for k in 1..3 {
        let (u_rose, clr_rose) = (u[k] && !u[k - 1], clr[k] && !clr[k - 1]);
        if toggle {
            if !clr[k] && u_rose {
                y = !y;
            } else if clr_rose {
                y = false;
            }
        } else if u_rose || clr_rose {
            y = !clr[k] && u[k];
        }
    }
    y
}

#[test]
fn latch_and_toggle_follow_their_mo_in_every_row_of_the_later_frame_table() {
    use Value::Boolean as B;
    let bits = |n: u32, i: u32| n >> i & 1 == 1;
    for class in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        let toggle = class.ends_with("Toggle");
        let block = make(class, &[]);
        let (mut kept, mut rows) = (0, 0);
        // (u: prev, v, s) x (clr: prev, v, s) x held: 128 rows.
        for n in 0..128u32 {
            let (u, clr, held) = (
                [bits(n, 0), bits(n, 1), bits(n, 2)],
                [bits(n, 3), bits(n, 4), bits(n, 5)],
                bits(n, 6),
            );
            // The event word: `u`'s previous `w` in bit 0, `clr`'s in bit 1 (issue #810).
            let mut region = vec![u64::from(held), u64::from(u[0]) | u64::from(clr[0]) << 1];
            let inputs = [B(u[1]), B(clr[1]), B(false), B(u[2]), B(false), B(clr[2])];
            let out = frame(block.as_ref(), &mut region, 1.0, false, &inputs);
            let got = real(&out[0]) == 1.0;
            let want = modelica_latch_toggle(toggle, u, clr, held);
            rows += 1;
            assert_eq!(got, want, "{class}: u {u:?}, clr {clr:?}, held {held}");
            // The rows a block that read `clr` true at the frame as a rise got wrong (the
            // output set, `clr` true before the frame and at it): the output is kept where
            // that block cleared it.
            if clr[0] && held && clr[1] {
                let cleared = modelica_latch_toggle(toggle, u, [false, clr[1], clr[2]], held);
                kept += usize::from(got != cleared);
            }
            // The frame stored both `w` values (false here) and the output.
            assert_eq!(region, [u64::from(got), 0], "{class} row {n}");
        }
        assert_eq!(rows, 128);
        // Of those 16 rows `Toggle` keeps the output in all; `Latch` in the 8 where `u` does
        // not rise in the first step and nothing rises in the second (any such rise evaluates
        // `not clr and u` again, the same either way).
        assert_eq!(kept, if toggle { 16 } else { 8 }, "{class}");
    }
}

/// A frame of `Latch` or `Toggle` with each input's `(v, w, s)`; returns the output.
fn latch_frame(
    block: &dyn Block,
    region: &mut [u64],
    initial: bool,
    u: (bool, bool, bool),
    clr: (bool, bool, bool),
) -> bool {
    use Value::Boolean as B;
    let inputs = [B(u.0), B(clr.0), B(u.1), B(u.2), B(clr.1), B(clr.2)];
    real(&frame(block, region, 1.0, initial, &inputs)[0]) == 1.0
}

#[test]
fn a_latch_set_at_a_sample_instant_stays_set_while_a_negated_sample_holds_clr_true() {
    // `u = SampleTrigger(2 s)`, `clr = Not(SampleTrigger(2 s))` at 1 s frames: at an instant
    // `u` is `(v, w, s) = (T, F, T)` and `clr` `(F, T, F)`; between instants `u` is all false
    // and `clr` all true. `clr` never rises (its `w` is true throughout), so `when clr` never
    // fires: OpenModelica 1.25.1 holds the latch at 1 (`LatchClearPilot`'s `latD`) and toggles it
    // at every instant after the first, where the initial equation and the sample cancel
    // (`togD`: 1 1 0 0 1 1 0 0 1 1).
    let instant = ((true, false, true), (false, true, false));
    let between = ((false, false, false), (true, true, true));
    for (class, want) in [
        ("CDL.Logical.Latch", [true; 10]),
        (
            "CDL.Logical.Toggle",
            [
                true, true, false, false, true, true, false, false, true, true,
            ],
        ),
    ] {
        let block = make(class, &[]);
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        for (k, want) in want.into_iter().enumerate() {
            let (u, clr) = if k % 2 == 0 { instant } else { between };
            // At the initial frame the graph passes `i` (samples false) in place of `v`.
            let (u, clr) = if k == 0 {
                ((false, u.1, u.2), (true, clr.1, clr.2))
            } else {
                (u, clr)
            };
            let got = latch_frame(block.as_ref(), &mut region, k == 0, u, clr);
            assert_eq!(got, want, "{class} frame {k}");
            // `clr`'s `w` is true at every frame, `u`'s false: the event word is 2.
            assert_eq!(region[1], 2, "{class} frame {k}");
        }
    }
}

#[test]
fn clr_clears_on_its_rise_and_not_again_while_it_is_held() {
    // Levels only (`v = w = s`). Frame 0: `u` true, `clr` false: set. Frame 1: `clr` rises:
    // cleared. Frames 2 and 3: `clr` held, `u` falls and rises again: `not clr and u` is false.
    // Frame 4: `clr` falls while `u` is held: no event, still false. Frame 5: `u` falls.
    // Frame 6: `u` rises with `clr` false: set.
    let level = |b: bool| (b, b, b);
    let frames = [
        (true, false),
        (true, true),
        (false, true),
        (true, true),
        (true, false),
        (false, false),
        (true, false),
    ];
    for (class, want) in [
        (
            "CDL.Logical.Latch",
            [true, false, false, false, false, false, true],
        ),
        (
            "CDL.Logical.Toggle",
            [true, false, false, false, false, false, true],
        ),
    ] {
        let block = make(class, &[]);
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        for (k, ((u, clr), want)) in frames.into_iter().zip(want).enumerate() {
            let got = latch_frame(block.as_ref(), &mut region, k == 0, level(u), level(clr));
            assert_eq!(got, want, "{class} frame {k}");
            assert_eq!(
                region,
                [u64::from(want), u64::from(u) | u64::from(clr) << 1],
                "{class} frame {k}"
            );
        }
    }
}

#[test]
fn clr_true_from_the_start_holds_the_output_false_and_is_no_rise_at_the_next_frame() {
    // `clr` true at the initial frame: the initial equations give false whatever `u` is, and
    // the stored `w` makes frame 1's `clr` no rise. With `u` rising there `Latch` evaluates
    // `not clr and u` (false) and `Toggle` does not toggle under `clr`.
    let level = |b: bool| (b, b, b);
    for class in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        for u0 in [false, true] {
            let block = make(class, &[]);
            let mut region = vec![0u64; block.state_len()];
            block.init_state(&mut region, &ParamTable::default());
            assert!(!latch_frame(
                block.as_ref(),
                &mut region,
                true,
                level(u0),
                level(true)
            ));
            assert_eq!(region, [0, u64::from(u0) | 2], "{class}");
            assert!(!latch_frame(
                block.as_ref(),
                &mut region,
                false,
                level(true),
                level(true)
            ));
            // `clr` falls with `u` held: nothing rises, the output stays false.
            assert!(!latch_frame(
                block.as_ref(),
                &mut region,
                false,
                level(true),
                level(false)
            ));
            assert_eq!(region, [0, 1], "{class}");
        }
    }
}

#[test]
fn u_and_clr_rising_together_leave_the_output_false_and_clr_falling_alone_does_not_set() {
    let level = |b: bool| (b, b, b);
    for class in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        for held in [false, true] {
            let block = make(class, &[]);
            // Output `held`, both inputs false before the frame.
            let mut region = vec![u64::from(held), 0];
            assert!(
                !latch_frame(block.as_ref(), &mut region, false, level(true), level(true)),
                "{class}: clear dominates a simultaneous rise"
            );
            assert_eq!(region, [0, 3], "{class}");
        }
    }
}

#[test]
fn only_the_two_defined_bits_of_the_event_word_are_read_and_written() {
    // A word with other bits set cannot be restored (the state contract refuses it); a direct
    // call that passes one reads bits 0 and 1 and writes a canonical word back.
    let level = |b: bool| (b, b, b);
    for class in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        let block = make(class, &[]);
        for word in [0u64, 1, 2, 3] {
            let mut clean = vec![1, word];
            let mut dirty = vec![1, word | 0xffff_ffff_ffff_fffc];
            let a = latch_frame(block.as_ref(), &mut clean, false, level(true), level(true));
            let b = latch_frame(block.as_ref(), &mut dirty, false, level(true), level(true));
            assert_eq!(a, b, "{class} word {word}");
            assert_eq!(clean, dirty, "{class} word {word}");
            assert_eq!(clean[1], 3, "{class} word {word}");
        }
    }
}
