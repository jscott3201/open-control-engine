//! Exact algebraic tests for `CDL.Logical` combinational blocks.
//! Expected values are derived directly from `_spec/03` §4.2–§4.4 and compared bit-exactly.

use std::sync::Arc;

use oce_model::{ParamTable, Value};

use super::{
    Block, BlockKind, BooleanToInteger, BooleanToReal, Ctx, IntegerAbs, IntegerAdd,
    IntegerAddParameter, IntegerConstant, IntegerEqual, IntegerGreater, IntegerGreaterEqual,
    IntegerGreaterEqualThreshold, IntegerGreaterThreshold, IntegerLess, IntegerLessEqual,
    IntegerLessEqualThreshold, IntegerLessThreshold, IntegerMax, IntegerMin, IntegerMultiply,
    IntegerSubtract, IntegerSwitch, IntegerToReal, LogicalConstant, LogicalSwitch, MultiAnd,
    MultiOr, Nand, NoopDiagnostics, Nor, Or, RealToInteger, Xor, lookup,
};

fn out(block: &dyn Block, inputs: &[Value]) -> Value {
    let diag = NoopDiagnostics;
    let cx = Ctx::new(0.0, &diag);
    let mut out = None;
    block.step_algebraic(&cx, inputs, &mut |idx, val| {
        assert_eq!(idx, 0, "algebraic blocks emit one output");
        out = Some(val);
    });
    out.expect("algebraic block must emit one output")
}

fn bool_out(block: &dyn Block, inputs: &[Value]) -> bool {
    match out(block, inputs) {
        Value::Boolean(y) => y,
        other => panic!("expected Boolean output, got {other:?}"),
    }
}

fn b(v: bool) -> Value {
    Value::Boolean(v)
}

fn i(v: i64) -> Value {
    Value::Integer(v)
}

fn r(v: f64) -> Value {
    Value::Real(v)
}

fn assert_one_out(block: &dyn Block, inputs: &[Value], want: Value) {
    let got = out(block, inputs);
    assert!(got.bit_eq(&want), "got {got:?}, want {want:?}");
}

fn assert_perturb_moves(block: &dyn Block, base: &[Value], variants: &[(usize, Value)]) {
    let base_y = out(block, base);
    for (idx, replacement) in variants {
        assert!(
            block.feeds_through(*idx, 0),
            "input {idx} must feed output 0"
        );
        let mut changed = base.to_vec();
        changed[*idx] = replacement.clone();
        let y = out(block, &changed);
        assert!(
            !y.bit_eq(&base_y),
            "perturbing input {idx} must move output; base={base_y:?}, y={y:?}"
        );
    }
}

fn assert_unselected_does_not_leak(
    block: &dyn Block,
    base: &[Value],
    idx: usize,
    replacement: Value,
) {
    let base_y = out(block, base);
    let mut changed = base.to_vec();
    changed[idx] = replacement;
    let y = out(block, &changed);
    assert!(
        y.bit_eq(&base_y),
        "unselected switch input {idx} leaked into output; base={base_y:?}, y={y:?}"
    );
}

#[test]
fn logical_truth_table_and_source_constant_are_bit_goldens() {
    let cases = [
        (false, false, false, true, true, false),
        (false, true, true, true, false, true),
        (true, false, true, true, false, true),
        (true, true, true, false, false, false),
    ];
    for (u1, u2, or, nand, nor, xor) in cases {
        let inputs = [b(u1), b(u2)];
        assert_eq!(bool_out(&Or, &inputs), or);
        assert_eq!(bool_out(&Nand, &inputs), nand);
        assert_eq!(bool_out(&Nor, &inputs), nor);
        assert_eq!(bool_out(&Xor, &inputs), xor);
    }

    assert_one_out(&LogicalConstant { k: true }, &[], b(true));
    assert_one_out(&LogicalConstant { k: false }, &[], b(false));
    assert_eq!(LogicalConstant { k: true }.kind(), BlockKind::Algebraic);
    assert!(!LogicalConstant { k: true }.feeds_through(0, 0));
}

#[test]
fn logical_switch_selector_order_and_non_leakage_are_pinned() {
    let sw = LogicalSwitch;
    assert_one_out(&sw, &[b(false), b(true), b(true)], b(false));
    assert_one_out(&sw, &[b(false), b(false), b(true)], b(true));
    assert_perturb_moves(
        &sw,
        &[b(false), b(true), b(true)],
        &[(0, b(true)), (1, b(false))],
    );
    assert_perturb_moves(
        &sw,
        &[b(true), b(false), b(false)],
        &[(2, b(true)), (1, b(true))],
    );
    assert_unselected_does_not_leak(&sw, &[b(false), b(true), b(true)], 2, b(false));
    assert_unselected_does_not_leak(&sw, &[b(true), b(false), b(false)], 0, b(false));
}

#[test]
fn logical_multi_reducers_handle_empty_single_and_ordered_vectors() {
    let empty_and = (lookup("CDL.Logical.MultiAnd").unwrap().make)(&ParamTable::default());
    let empty_or = (lookup("CDL.Logical.MultiOr").unwrap().make)(&ParamTable::default());
    assert!(!bool_out(empty_and.as_ref(), &[]));
    assert!(!bool_out(empty_or.as_ref(), &[]));

    assert!(bool_out(&MultiAnd::new(1), &[b(true)]));
    assert!(!bool_out(&MultiAnd::new(1), &[b(false)]));
    assert!(bool_out(&MultiOr::new(1), &[b(true)]));
    assert!(!bool_out(&MultiOr::new(1), &[b(false)]));

    let multi_and = MultiAnd::new(4);
    assert!(bool_out(&multi_and, &[b(true), b(true), b(true), b(true)]));
    assert!(!bool_out(
        &multi_and,
        &[b(true), b(true), b(false), b(true)]
    ));
    assert_perturb_moves(
        &multi_and,
        &[b(true), b(true), b(true), b(true)],
        &[(0, b(false)), (2, b(false)), (3, b(false))],
    );

    let multi_or = MultiOr::new(4);
    assert!(!bool_out(
        &multi_or,
        &[b(false), b(false), b(false), b(false)]
    ));
    assert!(bool_out(
        &multi_or,
        &[b(false), b(false), b(true), b(false)]
    ));
    assert_perturb_moves(
        &multi_or,
        &[b(false), b(false), b(false), b(false)],
        &[(0, b(true)), (2, b(true)), (3, b(true))],
    );
}

#[test]
fn algebraic_feedthrough_perturbation_matches_declared_contracts() {
    assert_perturb_moves(&Or, &[b(false), b(false)], &[(0, b(true)), (1, b(true))]);
    assert_perturb_moves(&Nand, &[b(true), b(true)], &[(0, b(false)), (1, b(false))]);
    assert_perturb_moves(&Nor, &[b(false), b(false)], &[(0, b(true)), (1, b(true))]);
    assert_perturb_moves(&Xor, &[b(false), b(false)], &[(0, b(true)), (1, b(true))]);
    assert_perturb_moves(&BooleanToInteger::default(), &[b(false)], &[(0, b(true))]);
    assert_perturb_moves(&BooleanToReal::default(), &[b(false)], &[(0, b(true))]);
    assert_perturb_moves(&IntegerToReal, &[i(1)], &[(0, i(2))]);
    assert_perturb_moves(&RealToInteger, &[r(0.4)], &[(0, r(0.5))]);

    assert_perturb_moves(&IntegerAbs, &[i(-2)], &[(0, i(3))]);
    assert_perturb_moves(&IntegerAdd, &[i(1), i(2)], &[(0, i(3)), (1, i(4))]);
    assert_perturb_moves(&IntegerSubtract, &[i(5), i(2)], &[(0, i(6)), (1, i(3))]);
    assert_perturb_moves(&IntegerMultiply, &[i(2), i(3)], &[(0, i(4)), (1, i(5))]);
    assert_perturb_moves(&IntegerAddParameter { p: 1 }, &[i(2)], &[(0, i(3))]);
    assert_perturb_moves(&IntegerMax, &[i(3), i(1)], &[(0, i(0)), (1, i(4))]);
    assert_perturb_moves(&IntegerMin, &[i(3), i(1)], &[(0, i(0)), (1, i(4))]);
    assert_perturb_moves(&IntegerEqual, &[i(2), i(2)], &[(0, i(1)), (1, i(3))]);
    assert_perturb_moves(&IntegerGreater, &[i(2), i(1)], &[(0, i(0)), (1, i(3))]);
    assert_perturb_moves(&IntegerGreaterThreshold { t: 1 }, &[i(2)], &[(0, i(1))]);
    assert_perturb_moves(&IntegerGreaterEqual, &[i(2), i(1)], &[(0, i(0)), (1, i(3))]);
    assert_perturb_moves(
        &IntegerGreaterEqualThreshold { t: 1 },
        &[i(1)],
        &[(0, i(0))],
    );
    assert_perturb_moves(&IntegerLess, &[i(1), i(2)], &[(0, i(3)), (1, i(0))]);
    assert_perturb_moves(&IntegerLessThreshold { t: 2 }, &[i(1)], &[(0, i(2))]);
    assert_perturb_moves(&IntegerLessEqual, &[i(1), i(2)], &[(0, i(3)), (1, i(0))]);
    assert_perturb_moves(&IntegerLessEqualThreshold { t: 2 }, &[i(2)], &[(0, i(3))]);

    for source in [
        &LogicalConstant { k: true } as &dyn Block,
        &IntegerConstant { k: 1 },
    ] {
        assert!(!source.feeds_through(0, 0));
    }
}

#[test]
fn algebraic_outputs_are_bit_deterministic_across_reruns() {
    let cases: &[(&dyn Block, &[Value])] = &[
        (&Or, &[b(false), b(true)]),
        (&Nand, &[b(true), b(true)]),
        (&Nor, &[b(false), b(false)]),
        (&Xor, &[b(true), b(false)]),
        (&LogicalSwitch, &[b(false), b(false), b(true)]),
        (&BooleanToInteger::default(), &[b(true)]),
        (&BooleanToReal::default(), &[b(true)]),
        (&IntegerToReal, &[i(9007199254740992)]),
        (&RealToInteger, &[r(-2.5)]),
        (&IntegerAbs, &[i(i64::MIN)]),
        (&IntegerAdd, &[i(i64::MAX), i(1)]),
        (&IntegerSubtract, &[i(i64::MIN), i(1)]),
        (&IntegerMultiply, &[i(i64::MAX), i(2)]),
        (&IntegerAddParameter { p: 1 }, &[i(i64::MAX)]),
        (&IntegerMax, &[i(i64::MIN), i(0)]),
        (&IntegerMin, &[i(i64::MIN), i(0)]),
        (&IntegerSwitch, &[i(1), b(false), i(9)]),
        (
            &IntegerEqual,
            &[i(9_007_199_254_740_993), i(9_007_199_254_740_993)],
        ),
        (&IntegerGreater, &[i(3), i(2)]),
        (&IntegerGreaterThreshold { t: 2 }, &[i(3)]),
        (&IntegerGreaterEqual, &[i(2), i(2)]),
        (&IntegerGreaterEqualThreshold { t: 2 }, &[i(2)]),
        (&IntegerLess, &[i(1), i(2)]),
        (&IntegerLessThreshold { t: 2 }, &[i(1)]),
        (&IntegerLessEqual, &[i(2), i(2)]),
        (&IntegerLessEqualThreshold { t: 2 }, &[i(2)]),
    ];
    for &(block, inputs) in cases {
        let first = out(block, inputs);
        let second = out(block, inputs);
        assert!(
            first.bit_eq(&second),
            "determinism failed for {:?}",
            block.signature().class_path
        );
    }
}

#[test]
fn registry_constructs_logical_conversion_and_integer_classes() {
    let logical = (lookup("CDL.Logical.Sources.Constant").unwrap().make)(&ParamTable {
        values: vec![(Arc::from("k"), b(true))],
    });
    assert_one_out(logical.as_ref(), &[], b(true));

    let b2i = (lookup("CDL.Conversions.BooleanToInteger").unwrap().make)(&ParamTable {
        values: vec![
            (Arc::from("integerTrue"), i(10)),
            (Arc::from("integerFalse"), i(-10)),
        ],
    });
    assert_one_out(b2i.as_ref(), &[b(false)], i(-10));

    let b2r = (lookup("CDL.Conversions.BooleanToReal").unwrap().make)(&ParamTable {
        values: vec![
            (Arc::from("realTrue"), r(2.0)),
            (Arc::from("realFalse"), r(-2.0)),
        ],
    });
    assert_one_out(b2r.as_ref(), &[b(true)], r(2.0));

    let iconst = (lookup("CDL.Integers.Sources.Constant").unwrap().make)(&ParamTable {
        values: vec![(Arc::from("k"), i(42))],
    });
    assert_one_out(iconst.as_ref(), &[], i(42));

    let addp = (lookup("CDL.Integers.AddParameter").unwrap().make)(&ParamTable {
        values: vec![(Arc::from("p"), i(5))],
    });
    assert_one_out(addp.as_ref(), &[i(7)], i(12));

    let gt = (lookup("CDL.Integers.GreaterThreshold").unwrap().make)(&ParamTable {
        values: vec![(Arc::from("t"), i(3))],
    });
    assert_one_out(gt.as_ref(), &[i(4)], b(true));

    let le = (lookup("CDL.Integers.LessEqualThreshold").unwrap().make)(&ParamTable {
        values: vec![(Arc::from("t"), i(3))],
    });
    assert_one_out(le.as_ref(), &[i(4)], b(false));
}

mod sample_trigger_rule {
    //! `SampleTrigger`'s firing rule and its two state words. The first frame emits `true` only
    //! on an instant (issue #800, decision 3) and a frame that spans several instants warns once
    //! (decision 2). The instants are the lattice `phase + k·period` for every integer `k`, so a
    //! run that starts before `t = 0` fires the instants before zero as the pinned
    //! `SampleTrigger.mo` does (issue #835, `docs/design/sample-trigger-negative-start.md`).

    use std::cell::Cell;

    use oce_model::{ParamTable, Value};

    use crate::{Block, Ctx, Diagnostics, Time, lookup};

    /// The flag word's two bits.
    const STARTED: u64 = 1;
    const WARNED: u64 = 2;
    /// The lowest and highest model times whose index on a 1 s lattice fits an `i64`.
    const LOWEST_TIME: f64 = -9_223_372_036_854_775_808.0;
    const HIGHEST_TIME: f64 = 9_223_372_036_854_773_760.0;

    #[derive(Default)]
    struct Count(Cell<usize>);
    impl Diagnostics for Count {
        fn warn(
            &self,
            _source: &str,
            _: u32,
            code: crate::RuntimeWarningCode,
            _message: &str,
            _t: Time,
        ) {
            assert_eq!(code, crate::RuntimeWarningCode::SampleTriggerSpan);
            self.0.set(self.0.get() + 1);
        }
    }

    fn trigger(period: f64, shift: f64) -> Box<dyn Block> {
        let table = ParamTable {
            values: vec![
                (std::sync::Arc::from("period"), Value::Real(period)),
                (std::sync::Arc::from("shift"), Value::Real(shift)),
            ],
        };
        (lookup("CDL.Logical.Sources.SampleTrigger").unwrap().make)(&table)
    }

    /// What a run leaves: each frame's output, the warnings, the last reached index and the flags.
    #[derive(Debug, PartialEq)]
    struct Run {
        outs: Vec<bool>,
        warnings: usize,
        index: i64,
        flags: u64,
    }

    /// One frame at `t` on `region`, marked initial or not: the output and the warnings it emits.
    fn frame(block: &dyn Block, region: &mut [u64], t: f64, initial: bool) -> (bool, usize) {
        let count = Count::default();
        let cx = Ctx::new(t, &count).with_initial(initial);
        let mut out = None;
        block.emit_from_state(&cx, &[], region, &mut |_, v| {
            out = Some(matches!(v, Value::Boolean(true)));
        });
        block.update_state(&cx, &[], region);
        (out.expect("one output"), count.0.get())
    }

    /// Frames at `times` from a freshly seeded region; `mark_first` says whether the first is
    /// marked initial, as the frame driver marks it.
    fn run_marked(block: &dyn Block, times: &[f64], mark_first: bool) -> Run {
        let mut region = vec![u64::MAX; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        assert_eq!(region, [0, 0], "the seed is `not started`");
        let (mut outs, mut warnings) = (Vec::new(), 0);
        for (k, &t) in times.iter().enumerate() {
            let (out, warned) = frame(block, &mut region, t, mark_first && k == 0);
            outs.push(out);
            warnings += warned;
        }
        Run {
            outs,
            warnings,
            index: region[0].cast_signed(),
            flags: region[1],
        }
    }

    fn run(block: &dyn Block, times: &[f64]) -> Run {
        run_marked(block, times, true)
    }

    #[test]
    fn the_first_frame_fires_only_on_an_instant_on_either_side_of_zero() {
        // On the grid (shift 0), and a hair before or after an instant (within 1e-9 * period):
        // at zero, after it and before it.
        for t0 in [
            0.0,
            -0.0,
            -1e-10,
            1e-10,
            5.0,
            -1.0,
            -5.0,
            -1.0 - 1e-10,
            -1.0 + 1e-10,
        ] {
            let got = run(trigger(1.0, 0.0).as_ref(), &[t0, t0 + 1.0]);
            assert_eq!(got.outs, [true, true], "t0 {t0}");
            assert_eq!(got.flags, STARTED, "t0 {t0}");
        }
        // Off the grid: no instant at the start; the next frame reaches the next instant.
        for t0 in [0.25, 0.5, 0.999, 100.3, -0.5, -2.5, -0.001, -100.3] {
            let got = run(trigger(1.0, 0.0).as_ref(), &[t0, t0 + 1.0]);
            assert_eq!(got.outs, [false, true], "t0 {t0}");
        }
        // Just outside the tolerance of the instant at -3 s, on either side: not an instant.
        for t0 in [-3.0 - 1e-8, -3.0 + 1e-8] {
            assert_eq!(run(trigger(1.0, 0.0).as_ref(), &[t0]).outs, [false], "{t0}");
        }
        // Before the first non-negative instant (shift 0.5): false, then the instant at 0.5 s.
        assert_eq!(
            run(trigger(1.0, 0.5).as_ref(), &[0.0, 1.0]).outs,
            [false, true]
        );
        // A daily period: one week before zero is an instant, 660000 s before it is not.
        assert_eq!(
            run(trigger(86_400.0, 0.0).as_ref(), &[-604_800.0]).outs,
            [true]
        );
        assert_eq!(
            run(trigger(86_400.0, 0.0).as_ref(), &[-660_000.0]).outs,
            [false]
        );
    }

    #[test]
    fn the_first_frame_anchors_the_index_at_any_sign() {
        for (t0, index) in [
            (0.0, 0),
            (-0.0, 0),
            (0.5, 0),
            (7.0, 7),
            (-0.5, -1),
            (-1.0, -1),
            (-2.5, -3),
            (-660_000.0, -660_000),
        ] {
            let got = run(trigger(1.0, 0.0).as_ref(), &[t0]);
            assert_eq!((got.index, got.flags), (index, STARTED), "t0 {t0}");
        }
        let daily = run(trigger(86_400.0, 0.0).as_ref(), &[-660_000.0]);
        assert_eq!((daily.index, daily.flags), (-8, STARTED));
    }

    #[test]
    fn a_run_from_before_zero_fires_every_instant_it_reaches() {
        // Between instants: the start is none, then -2, -1, 0 and 1 s are each reached once.
        let off = run(trigger(1.0, 0.0).as_ref(), &[-2.5, -1.5, -0.5, 0.5, 1.5]);
        assert_eq!(off.outs, [false, true, true, true, true]);
        assert_eq!((off.index, off.warnings), (1, 0));
        // On an instant: every frame from -3 s on.
        let on = run(trigger(1.0, 0.0).as_ref(), &[-3.0, -2.0, -1.0, 0.0, 1.0]);
        assert_eq!(on.outs, [true; 5]);
        // Finer than the period: only the frame that reaches an instant.
        let fine = run(
            trigger(2.0, 0.0).as_ref(),
            &[-4.0, -3.5, -3.0, -2.5, -2.0, -1.5, -1.0, -0.5, 0.0],
        );
        assert_eq!(
            fine.outs,
            [true, false, false, false, true, false, false, false, true]
        );
        // A phase: period 2 s shifted by 0.5 s has instants at ..., -3.5, -1.5, 0.5, 2.5.
        let shifted = run(
            trigger(2.0, 0.5).as_ref(),
            &[-3.5, -2.5, -1.5, -0.5, 0.5, 1.5],
        );
        assert_eq!(shifted.outs, [true, false, true, false, true, false]);
        // A shift above the period and a negative shift are their phase: the same lattice.
        for shift in [2.5, -1.5, -3.5, 4.5] {
            let same = run(
                trigger(2.0, shift).as_ref(),
                &[-3.5, -2.5, -1.5, -0.5, 0.5, 1.5],
            );
            assert_eq!(same.outs, shifted.outs, "shift {shift}");
        }
        // The frame 1e-10 periods before the boundary is inside its early window.
        let early = run(trigger(1.0, 0.0).as_ref(), &[-3.5, -3.0 - 1e-10, -2.5]);
        assert_eq!(early.outs, [false, true, false]);
    }

    #[test]
    fn a_daily_trigger_from_minus_660000_s_fires_the_eight_midnights_to_zero() {
        // The run of issue #835: `period = 86400`, `shift = 0`, from -660000 s to 0 s. The
        // pinned source fires at -604800, -518400, ..., -86400 and 0 s: eight instants.
        let block = trigger(86_400.0, 0.0);
        let times: Vec<f64> = (0..=55)
            .map(|n| -660_000.0 + 12_000.0 * f64::from(n))
            .collect();
        assert_eq!(times[55], 0.0);
        let got = run(block.as_ref(), &times);
        let fired: Vec<f64> = times
            .iter()
            .zip(&got.outs)
            .filter_map(|(t, y)| y.then_some(*t))
            .collect();
        // Each midnight is seen at the first 12000 s frame at or after it.
        assert_eq!(
            fired,
            [
                -600_000.0, -516_000.0, -432_000.0, -336_000.0, -252_000.0, -168_000.0, -84_000.0,
                0.0
            ]
        );
        assert_eq!((got.index, got.warnings, got.flags), (0, 0, STARTED));
        // The lattice does not depend on the start: from zero on, a run started at zero fires
        // the same frames.
        let onward: Vec<f64> = (0..=30).map(|n| 12_000.0 * f64::from(n)).collect();
        let from_zero = run(block.as_ref(), &onward);
        let mut both = times.clone();
        both.extend_from_slice(&onward[1..]);
        let from_before = run(block.as_ref(), &both);
        assert_eq!(from_before.outs[55..], from_zero.outs[..]);
        assert_eq!(from_before.index, from_zero.index);
        // And the run repeats bit for bit.
        assert_eq!(run(block.as_ref(), &both), from_before);
    }

    #[test]
    fn a_first_frame_just_after_an_instant_fires() {
        // Owner ruling of 2026-12-01 on issue #835: an instant is any lattice point within
        // `1e-9 * period`, on either side, so a run that starts inside that window after an
        // instant fires on its first frame. The pinned source does not: its first instant is at
        // or after the start's own period.
        //
        // A daily period shifted by -5e-5 s: the phase is 86399.99995 s, so the lattice point
        // `k = -1` lies 5e-5 s before zero, inside the 8.64e-5 s window.
        let daily = trigger(86_400.0, -5e-5);
        let got = run(daily.as_ref(), &[0.0, 86_399.0, 86_400.0]);
        assert_eq!(got.outs, [true, false, true]);
        assert_eq!(run(daily.as_ref(), &[0.0]).index, -1);
        // Outside the window (1e-4 s after the instant) the start is no instant.
        assert_eq!(run(trigger(86_400.0, -1e-4).as_ref(), &[0.0]).outs, [false]);
        // `shift = -1e-17` at a 1 s period: the floored modulo gives a phase of exactly the
        // period, so the lattice point `k = -1` is exactly zero.
        let folded = trigger(1.0, -1e-17);
        let got = run(folded.as_ref(), &[0.0, 0.5, 1.0]);
        assert_eq!(got.outs, [true, false, true]);
        assert_eq!(run(folded.as_ref(), &[0.0]).index, -1);
        // The same window after `t = 0`, which the block had before the ruling: a phase 5e-10 s
        // below the period, and a start 1e-10 s after 1 s.
        assert_eq!(
            run(trigger(1.0, -5e-10).as_ref(), &[1.000_000_000_1]).outs,
            [true]
        );
    }

    #[test]
    fn an_unstarted_region_is_the_first_frame_whatever_the_context_says() {
        // A direct caller that never marks a frame initial gets the first-frame rule from the
        // region alone: the same outputs, warnings and words as the marked run.
        for times in [
            &[0.0, 1.0, 2.0][..],
            &[0.3, 1.3],
            &[-2.5, -1.5, 0.5],
            &[-3.0, -2.0],
            &[1000.0, 1001.0],
            &[-1000.5, -999.5],
            &[0.0, 2.5, 6.0],
        ] {
            let block = trigger(1.0, 0.0);
            assert_eq!(
                run_marked(block.as_ref(), times, false),
                run_marked(block.as_ref(), times, true),
                "{times:?}"
            );
        }
        // And a started region is a later frame even when the context is marked initial: it
        // fires on a new index and warns on a span.
        let block = trigger(1.0, 0.0);
        let mut region = vec![0u64; 2];
        block.init_state(&mut region, &ParamTable::default());
        assert_eq!(frame(block.as_ref(), &mut region, 0.0, true), (true, 0));
        assert_eq!(frame(block.as_ref(), &mut region, 0.5, true), (false, 0));
        assert_eq!(frame(block.as_ref(), &mut region, 2.5, true), (true, 1));
        assert_eq!(region, [2, STARTED | WARNED]);
    }

    #[test]
    fn a_frame_spanning_several_instants_warns_once_and_keeps_the_index() {
        let block = trigger(1.0, 0.0);
        // 0 -> 2.5 spans the instants 1 and 2: one warning; 2.5 -> 6 spans 3 to 6: none more.
        let got = run(block.as_ref(), &[0.0, 2.5, 6.0, 7.0]);
        assert_eq!(got.outs, [true, true, true, true]);
        assert_eq!(
            (got.warnings, got.index, got.flags),
            (1, 7, STARTED | WARNED)
        );
        // One instant per frame never warns; the first frame never does, however far its time
        // is from zero, on either side.
        for times in [
            &[0.0, 1.0, 2.0, 3.0][..],
            &[1000.0, 1001.0],
            &[-1000.0, -999.0],
            &[-1000.5, -999.5],
            &[-2.5, -1.5, -0.5, 0.5],
        ] {
            let got = run(block.as_ref(), times);
            assert_eq!((got.warnings, got.flags), (0, STARTED), "{times:?}");
        }
        // Spans before zero and across it warn as spans after it do.
        for (times, index) in [
            (&[-5.0, -2.5][..], -3),
            (&[-0.5, 1.5], 1),
            (&[-4.0, 4.0], 4),
        ] {
            let got = run(block.as_ref(), times);
            assert_eq!(
                (got.warnings, got.index, got.flags),
                (1, index, STARTED | WARNED),
                "{times:?}"
            );
        }
        // A start before the first non-negative instant (shift 0.5), then two instants at once.
        let got = run(trigger(1.0, 0.5).as_ref(), &[0.0, 2.0]);
        assert_eq!(
            (got.warnings, got.index, got.flags),
            (1, 1, STARTED | WARNED)
        );
    }

    #[test]
    fn the_span_test_does_not_overflow_across_the_whole_index_range() {
        // From the lowest representable time to the highest: the indices are `i64::MIN` and
        // `i64::MAX - 2047`, whose difference does not fit an `i64`. One warning, no panic (this
        // runs under debug codegen, where an overflowing subtraction would panic).
        let block = trigger(1.0, 0.0);
        let got = run(block.as_ref(), &[LOWEST_TIME, HIGHEST_TIME]);
        assert_eq!(got.outs, [true, true]);
        assert_eq!(
            (got.warnings, got.index, got.flags),
            (1, i64::MAX - 2047, STARTED | WARNED)
        );
        assert_eq!(run(block.as_ref(), &[LOWEST_TIME]).index, i64::MIN);
        // Past the range the index saturates: one more frame fires, then none, with no panic.
        let got = run(block.as_ref(), &[LOWEST_TIME, 1e30, 1e31]);
        assert_eq!(got.outs, [true, true, false]);
        assert_eq!((got.warnings, got.index), (1, i64::MAX));
        // Time moving back leaves the index where it was.
        let got = run(block.as_ref(), &[5.0, -5.0, 5.5, 6.0]);
        assert_eq!(got.outs, [true, false, false, true]);
        assert_eq!((got.warnings, got.index), (0, 6));
    }

    #[test]
    fn a_reseeded_region_starts_again_and_rearms_the_warning() {
        let block = trigger(1.0, 0.0);
        let mut region = vec![0u64; 2];
        block.init_state(&mut region, &ParamTable::default());
        assert_eq!(frame(block.as_ref(), &mut region, -4.0, true), (true, 0));
        assert_eq!(frame(block.as_ref(), &mut region, -1.5, false), (true, 1));
        assert_eq!(region, [(-2i64).cast_unsigned(), STARTED | WARNED]);
        // A `resume` seeds the region again: the next frame anchors anew, off the grid here,
        // and a later span warns again.
        block.init_state(&mut region, &ParamTable::default());
        assert_eq!(region, [0, 0]);
        assert_eq!(frame(block.as_ref(), &mut region, 10.5, true), (false, 0));
        assert_eq!(region, [10, STARTED]);
        assert_eq!(frame(block.as_ref(), &mut region, 13.0, false), (true, 1));
    }

    #[test]
    fn the_warned_flag_does_not_change_what_the_block_emits() {
        let block = trigger(1.0, 0.0);
        let times = [-3.0, -0.5, 0.0, 0.5, 1.0, 6.0, 6.5];
        // The same run, with the flag cleared after every frame: the same outputs and index.
        let mut a = vec![0u64; 2];
        let mut b = vec![0u64; 2];
        block.init_state(&mut a, &ParamTable::default());
        block.init_state(&mut b, &ParamTable::default());
        let mut warned = 0;
        for (k, &t) in times.iter().enumerate() {
            let (ya, wa) = frame(block.as_ref(), &mut a, t, k == 0);
            let (yb, _) = frame(block.as_ref(), &mut b, t, k == 0);
            assert_eq!(ya, yb, "t {t}");
            warned += wa;
            b[1] &= !WARNED;
            assert_eq!(a[0], b[0], "t {t}");
        }
        assert_eq!((warned, a[1], b[1]), (1, STARTED | WARNED, STARTED));
    }

    #[test]
    fn the_state_contract_accepts_exactly_the_two_words_domain() {
        let block = trigger(1.0, 0.0);
        let check = |words: &[u64], t: f64| block.validate_state(words, t, t);
        let ok = |index: i64, flags: u64, t: f64| check(&[index.cast_unsigned(), flags], t).is_ok();
        // The index of the model time, at any sign, started, warned or not. A warned region is
        // accepted at a negative index and at index 0: the block does not know where it started.
        for (index, t) in [
            (3, 3.5),
            (0, 0.0),
            (0, 0.5),
            (-1, -0.5),
            (-4, -3.5),
            (-4, -4.0),
            (i64::MIN, LOWEST_TIME),
            (i64::MAX - 2047, HIGHEST_TIME),
        ] {
            assert!(ok(index, STARTED, t), "index {index} at {t}");
            assert!(
                ok(index, STARTED | WARNED, t),
                "warned index {index} at {t}"
            );
        }
        // Refused: another index, ahead, behind, of the other sign or at an extreme.
        for (index, t) in [
            (2, 3.5),
            (4, 3.5),
            (-3, 3.5),
            (-4, 3.5),
            (0, 3.5),
            (i64::MIN, 3.5),
            (i64::MAX, 3.5),
            (-3, -3.5),
            (-5, -3.5),
            (3, -3.5),
            (4, -3.5),
            (0, -3.5),
            (i64::MIN, -3.5),
            (i64::MAX, -3.5),
            (0, -0.5),
            (-1, 0.0),
        ] {
            for flags in [STARTED, STARTED | WARNED] {
                let refusal = check(&[index.cast_unsigned(), flags], t).unwrap_err();
                assert!(refusal.contains("does not match model time"), "{refusal}");
            }
        }
        // Refused: a region that is not two words.
        for words in [&[][..], &[3][..], &[3, STARTED, 0][..], &[STARTED][..]] {
            let refusal = check(words, 3.5).unwrap_err();
            assert!(refusal.contains("state length"), "{refusal}");
        }
        // Refused: every bit outside the two flags, alone and beside them.
        for bit in 2..64 {
            for flags in [1u64 << bit, STARTED | 1 << bit, STARTED | WARNED | 1 << bit] {
                assert!(!ok(3, flags, 3.5), "flags {flags:#x}");
            }
        }
        assert!(!ok(3, u64::MAX, 3.5));
        // Refused: `STARTED` clear after a completed frame, the seed included.
        for flags in [0, WARNED] {
            let refusal = check(&[3, flags], 3.5).unwrap_err();
            assert!(refusal.contains("not started"), "{refusal}");
        }
        assert!(check(&[0, 0], 0.0).is_err());
        // Refused: a model time whose index is not an `i64`.
        for t in [1e30, -1e30, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let refusal = check(&[0, STARTED], t).unwrap_err();
            assert!(refusal.contains("not representable"), "{t}: {refusal}");
        }
        // What a run leaves validates at its last frame, before zero and after it.
        for times in [&[-2.5, -1.5][..], &[-4.0, -1.5, 1.0], &[0.0, 2.5], &[-7.0]] {
            let got = run(block.as_ref(), times);
            let last = times[times.len() - 1];
            assert!(ok(got.index, got.flags, last), "{times:?}");
        }
    }

    #[test]
    fn representable_times_are_those_whose_index_fits_an_i64() {
        let block = trigger(1.0, 0.0);
        let region = [0u64, 0];
        for t in [0.0, -0.0, -1.0, -660_000.0, LOWEST_TIME, HIGHEST_TIME] {
            assert!(block.time_is_representable(t, &region), "{t}");
        }
        for t in [
            -9_223_372_036_854_777_856.0,
            9_223_372_036_854_775_808.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert!(!block.time_is_representable(t, &region), "{t}");
        }
        assert!(block.simulation_time_is_representable(LOWEST_TIME, HIGHEST_TIME, &region));
        assert!(block.simulation_time_is_representable(-660_000.0, 0.0, &region));
        assert!(!block.simulation_time_is_representable(-1e30, 0.0, &region));
        assert!(!block.simulation_time_is_representable(0.0, 1e30, &region));
    }
}
