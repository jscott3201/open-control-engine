//! Boundary, cadence and admission tests for the periodic sample clocks.

use crate::sample_lattice::locate;
use crate::{
    Block, Ctx, FirstOrderHold, NoopDiagnostics, SampleTrigger, Sampler, UnitDelay, ZeroOrderHold,
};
use oce_model::{ParamTable, Value};

fn clocks(p: f64) -> [(Box<dyn Block>, usize); 5] {
    [
        (
            Box::new(SampleTrigger {
                period: p,
                shift: 0.0,
            }),
            0,
        ),
        (Box::new(Sampler { sample_period: p }), 2),
        (Box::new(ZeroOrderHold { sample_period: p }), 2),
        (Box::new(FirstOrderHold { sample_period: p }), 2),
        (
            Box::new(UnitDelay {
                sample_period: p,
                y_start: -1.0,
            }),
            3,
        ),
    ]
}

fn frame(block: &dyn Block, state: &mut [u64], time: f64, input: f64, first: bool) -> Value {
    let ctx = Ctx::new(time, &NoopDiagnostics).with_initial(first);
    let inputs = [Value::Real(input)];
    let mut output = None;
    block.emit_from_state(&ctx, &inputs, state, &mut |_, value| output = Some(value));
    block.update_state(&ctx, &inputs, state);
    output.unwrap()
}

#[test]
fn negative_starts_sample_on_the_authored_decisecond_grid() {
    check_decisecond_grid([-1_767_225_600, -31_536_000]);
}

#[test]
fn positive_starts_sample_on_the_authored_decisecond_grid() {
    check_decisecond_grid([31_536_000, 1_767_225_600]);
}

fn check_decisecond_grid(starts: [i64; 2]) {
    // Start and period are multiples of 0.6 s. Count integer tenths rather
    // than reconstructing a quotient from the actual rounded frame times.
    for start in starts {
        for (clock, index_word) in clocks(0.6) {
            for product_clock in [false, true] {
                let mut state = vec![0; clock.state_len()];
                clock.init_state(&mut state, &ParamTable::default());
                for n in 0..2048 {
                    let t = if product_clock {
                        start as f64 + f64::from(n) * 0.3
                    } else {
                        (start * 10 + i64::from(3 * n)) as f64 / 10.0
                    };
                    let input = f64::from(n + 1);
                    let y = frame(&*clock, &mut state, t, input, n == 0);
                    let due = n % 2 == 0;
                    let expected_index =
                        i64::from(n / 2) + if index_word == 0 { start * 10 / 6 } else { 0 };
                    assert_eq!(
                        state[index_word].cast_signed(),
                        expected_index,
                        "{start} {n}"
                    );
                    match clock.signature().class_path {
                        "CDL.Logical.Sources.SampleTrigger" => {
                            assert!(y.bit_eq(&Value::Boolean(due)))
                        }
                        "CDL.Discrete.Sampler" => {
                            assert!(y.bit_eq(&Value::Real(f64::from(2 * (n / 2) + 1))))
                        }
                        "CDL.Discrete.ZeroOrderHold" => {
                            assert_eq!(state[0], f64::from(2 * (n / 2) + 1).to_bits())
                        }
                        "CDL.Discrete.FirstOrderHold" => {
                            assert_eq!(state[4], f64::from(2 * (n / 2) + 1).to_bits())
                        }
                        "CDL.Discrete.UnitDelay" => {
                            assert_eq!(state[1], f64::from(2 * (n / 2) + 1).to_bits())
                        }
                        path => panic!("unexpected clock: {path}"),
                    }
                }
            }
        }
    }
}

#[test]
fn first_frame_gates_use_the_clock_window_on_both_sides() {
    let boundary = 31_536_000_f64;
    let unit = boundary.next_up() - boundary;
    for (units, expected) in [(-16, false), (-1, true), (0, true), (1, true), (16, false)] {
        let t = boundary + f64::from(units) * unit;
        for (block, word) in clocks(1.) {
            let mut state = vec![0; block.state_len()];
            block.init_state(&mut state, &ParamTable::default());
            let y = frame(&*block, &mut state, t, 10., true);
            if word == 0 {
                assert!(y.bit_eq(&Value::Boolean(expected)));
            } else if word == 3 {
                assert_eq!(
                    state[1],
                    if expected { 10.0_f64 } else { -1.0_f64 }.to_bits()
                );
            }
            block.validate_state(&state, t, t).unwrap();
        }
    }
}

#[test]
fn both_edge_witnesses_are_inside_the_proven_band() {
    // In these two cells P=1, b=0 and no reconstruction changes binade.
    for (anchor, t) in [
        (0.0, -1_152_921_510.0 / (1_u64 << 60) as f64),
        (-1_073_741_824.0, -257.0 / (1_u64 << 28) as f64),
    ] {
        let spacing = |x: f64| x.abs().next_up() - x.abs();
        let tol = 1e-9 + 4. * spacing(anchor);
        let error = 2. * spacing(t - anchor) + 2. * spacing(1.);
        assert!(tol + error < 0.25 && (-t - tol).abs() < error);
        let boundary_index = -anchor as i64;
        let choice = locate(t, anchor, 1., false);
        assert!([boundary_index - 1, boundary_index].contains(&(choice.index as i64)));
        assert_eq!(choice.on_grid, choice.index as i64 == boundary_index);
        for (gap, expected) in [
            (tol + 2. * error, boundary_index - 1),
            (tol - 2. * error, boundary_index),
            (0., boundary_index),
        ] {
            assert_eq!(locate(-gap, anchor, 1., false).index as i64, expected);
        }
    }
}

#[test]
fn indices_do_not_reverse_at_binade_edges_or_the_quarter_cell_cap() {
    for e in 0..=62 {
        for sign in [-1.0, 1.0] {
            let t = sign * (1_u64 << e) as f64;
            for anchor in [0., 0.5, 8.344_650_268_554_688e-7, t] {
                let mut previous = i64::MIN;
                for now in [
                    t.next_down().next_down(),
                    t.next_down(),
                    t,
                    t.next_up(),
                    t.next_up().next_up(),
                ] {
                    let index = locate(now, anchor, 1., false).index as i64;
                    assert!(index >= previous, "time={now:?}, anchor={anchor:?}");
                    previous = index;
                }
            }
        }
    }
}

#[test]
fn crossing_zero_respects_each_clocks_anchor_and_rejects_adjacent_stored_indices() {
    let start = -1_073_741_824.;
    for (block, word) in clocks(1.) {
        let mut state = vec![0; block.state_len()];
        block.init_state(&mut state, &ParamTable::default());
        let zero_index = if word == 0 { 0 } else { 1_073_741_824 };
        let mut previous = i64::MIN;
        for (n, t) in [start, -0.5, -257. / 268_435_456., -1. / 268_435_456., 0.]
            .into_iter()
            .enumerate()
        {
            frame(&*block, &mut state, t, n as f64, n == 0);
            let index = state[word].cast_signed();
            assert!(index >= previous);
            match n {
                1 => assert_eq!(index, zero_index - 1),
                2 if word != 0 => assert!([zero_index - 1, zero_index].contains(&index)),
                2 | 3 if word == 0 => assert_eq!(index, -1),
                3 | 4 => assert_eq!(index, zero_index),
                _ => {}
            }
            previous = index;
            block.validate_state(&state, t, t).unwrap();
            for adjacent in [index - 1, index + 1] {
                let mut corrupt = state.clone();
                corrupt[word] = adjacent.cast_unsigned();
                assert!(block.validate_state(&corrupt, t, t).is_err());
            }
        }
    }
}

#[test]
fn trailing_first_frame_endpoint_is_open_only_for_the_trigger() {
    // Force the exact quarter-cell cap, with a representable quarter-cell offset.
    let anchor = (1_i64 << 48) as f64;
    let t = anchor + 0.25;
    assert!(!locate(t, anchor, 1., false).on_grid);
    assert!(locate(t, anchor, 1., true).on_grid);
    assert!(!locate(t.next_up(), anchor, 1., true).on_grid);
}

#[test]
fn third_second_period_keeps_the_six_decimal_start_for_discrete_only() {
    let start = 0.5;
    let t = 0.666_666_4;
    for (block, word) in clocks(1. / 3.) {
        let mut state = vec![0; block.state_len()];
        block.init_state(&mut state, &ParamTable::default());
        frame(&*block, &mut state, start, 1., true);
        if word != 0 {
            assert_eq!(state[word - 1], 0.333_333_f64.to_bits());
            assert_eq!(state[word].cast_signed(), 0);
        }
        let y = frame(&*block, &mut state, t, 2., false);
        assert_eq!(state[word].cast_signed(), 1);
        if word == 0 {
            assert!(y.bit_eq(&Value::Boolean(false)));
        }
        block.validate_state(&state, t, t).unwrap();
    }
}
