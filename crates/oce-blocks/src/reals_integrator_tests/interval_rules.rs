//! The rules of `docs/design/block-wise-hold.md` §1 on `CDL.Reals.IntegratorWithReset`: what the
//! first frame, a zero step, a reset and a non-finite held value do to each state word, and one
//! interval against the same interval in parts. Values are chosen so that the products and sums
//! are exact in binary64, except where a test says otherwise.

use oce_model::Value;

use super::{drive, init_region, inputs, step};
use crate::tests::clocked_region::Region;
use crate::{Block, IntegratorWithReset, NoopDiagnostics};

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
/// The state words: the integral, the previous trigger and the held `u`.
const X: usize = 0;
const PREV_TRIGGER: usize = 1;
const HELD_U: usize = 2;

fn block(k: f64, y_start: f64) -> IntegratorWithReset {
    IntegratorWithReset { k, y_start }
}

fn real(value: &Value) -> f64 {
    match value {
        Value::Real(y) => *y,
        other => panic!("expected a Real, got {other:?}"),
    }
}

#[test]
fn the_first_frame_emits_the_start_and_only_holds_the_input() {
    // Whatever time the clock starts at: no interval ends at the first frame.
    for start in [-7.5, 0.0, 1.7e9] {
        let block = block(4.0, 1.5);
        let mut region = init_region(&block);
        assert_eq!(region[HELD_U], 0);
        let y = step(&block, &mut region, start, &inputs(3.0, 9.0, false));
        assert!(y.bit_eq(&Value::Real(1.5)), "from {start}: {y:?}");
        assert_eq!(region[X], 1.5f64.to_bits());
        assert_eq!(region[PREV_TRIGGER], 0);
        assert_eq!(region[HELD_U], 3.0f64.to_bits());
    }
}

#[test]
fn an_interval_integrates_the_input_of_the_frame_that_starts_it() {
    // `u` steps from 2 to 100 at the frame at 1.5 s, where the interval ends: y = 1 + 4*2*1.5.
    let block = block(4.0, 1.0);
    let (trace, region) = drive(&block, &[(0.0, 2.0, 0.0, false), (1.5, 100.0, 0.0, false)]);
    assert!(trace[1].bit_eq(&Value::Real(13.0)), "{trace:?}");
    assert_eq!(region[HELD_U], 100.0f64.to_bits());
}

#[test]
fn a_zero_step_keeps_every_word_but_the_held_input() {
    // The interval state here is a value the update's arithmetic could not reproduce by adding a
    // zero: `-0.0`, which `-0.0 + 0.0` would turn into `+0.0`. The held input is replaced.
    let block = block(1.0, -0.0);
    let mut region = init_region(&block);
    step(&block, &mut region, 0.0, &inputs(5.0, 0.0, true));
    let before = region.clone();
    // A repeated time, spelt either way.
    for t in [0.0, -0.0, 0.0] {
        let y = step(&block, &mut region, t, &inputs(5.0, 0.0, true));
        assert!(y.bit_eq(&Value::Real(-0.0)), "at {t:?}: {y:?}");
        assert_eq!(*region, *before, "every word, bit for bit");
    }
    step(&block, &mut region, 0.0, &inputs(-8.0, 0.0, true));
    assert_eq!(region[..HELD_U], before[..HELD_U]);
    assert_eq!(region[HELD_U], (-8.0f64).to_bits());
    // The next interval takes the last input given at its start.
    let y = step(&block, &mut region, 0.5, &inputs(0.0, 0.0, true));
    assert!(y.bit_eq(&Value::Real(-4.0)), "{y:?}");
}

#[test]
fn a_reset_replaces_the_interval_before_it_and_starts_the_one_after() {
    let block = block(2.0, 0.0);
    let steps = [
        (0.0, 3.0, 0.0, false),
        (1.0, 5.0, 40.0, true),
        (1.5, 0.0, 0.0, true),
    ];
    let (trace, region) = drive(&block, &steps);
    // The reset frame emits 40, not 40 + 2*3*1. The interval after it integrates the `u` of the
    // reset frame: 40 + 2*5*0.5.
    assert_eq!(
        trace.iter().map(real).collect::<Vec<_>>(),
        [0.0, 40.0, 45.0]
    );
    assert_eq!(region[X], 45.0f64.to_bits());
}

#[test]
fn a_reset_at_a_zero_step_replaces_the_integral() {
    let block = block(1.0, 0.0);
    let mut region = init_region(&block);
    step(&block, &mut region, 0.0, &inputs(1.0, 9.0, false));
    step(&block, &mut region, 2.0, &inputs(1.0, 9.0, false));
    let y = step(&block, &mut region, 2.0, &inputs(6.0, 9.0, true));
    assert!(y.bit_eq(&Value::Real(9.0)), "{y:?}");
    assert_eq!(region[X], 9.0f64.to_bits());
    assert_eq!(region[HELD_U], 6.0f64.to_bits());
}

#[test]
fn a_non_finite_held_input_is_stored_canonical_and_a_reset_recovers() {
    let block = block(1.0, 0.0);
    // A NaN with a payload and its sign set is held, integrated and emitted with the one
    // canonical pattern.
    let payload = f64::from_bits(0xfff8_0000_dead_beef);
    for (u, held, integral) in [
        (payload, CANONICAL_NAN, CANONICAL_NAN),
        (
            f64::INFINITY,
            f64::INFINITY.to_bits(),
            f64::INFINITY.to_bits(),
        ),
        (
            f64::NEG_INFINITY,
            f64::NEG_INFINITY.to_bits(),
            f64::NEG_INFINITY.to_bits(),
        ),
    ] {
        let mut region = init_region(&block);
        // The frame that supplies it still shows the integral up to its own time.
        let y = step(&block, &mut region, 0.0, &inputs(u, 7.0, false));
        assert!(y.bit_eq(&Value::Real(0.0)), "{y:?}");
        assert_eq!((region[X], region[HELD_U]), (0, held));
        // The interval it holds over carries it, and it stays once `u` is finite again.
        for t in [1.0, 2.0] {
            let y = step(&block, &mut region, t, &inputs(1.0, 7.0, false));
            assert_eq!(real(&y).to_bits(), integral, "at {t}");
            assert_eq!(region[X], integral, "at {t}");
        }
        let y = step(&block, &mut region, 3.0, &inputs(1.0, 7.0, true));
        assert!(y.bit_eq(&Value::Real(7.0)), "{y:?}");
        let y = step(&block, &mut region, 4.0, &inputs(1.0, 7.0, true));
        assert!(y.bit_eq(&Value::Real(8.0)), "{y:?}");
    }
    // A reset at the frame after a non-finite `u` discards the interval that `u` spoiled.
    let mut region = init_region(&block);
    step(&block, &mut region, 0.0, &inputs(f64::NAN, 7.0, false));
    let y = step(&block, &mut region, 1.0, &inputs(1.0, 7.0, true));
    assert!(y.bit_eq(&Value::Real(7.0)), "{y:?}");
    assert_eq!(region[X], 7.0f64.to_bits());
    // A reset *value* with a payload is stored canonical, as it is emitted.
    step(&block, &mut region, 2.0, &inputs(1.0, payload, false));
    let y = step(&block, &mut region, 3.0, &inputs(1.0, payload, true));
    assert_eq!(real(&y).to_bits(), CANONICAL_NAN);
    assert_eq!(region[X], CANONICAL_NAN);
}

#[test]
fn one_interval_equals_the_same_interval_in_parts_with_the_input_held() {
    // With `u` held, frames in between only show the integral on its way: exact on a grid where
    // every product and sum is.
    let block = block(0.5, -2.0);
    let whole = drive(&block, &[(0.0, 3.0, 0.0, false), (4.0, 1.0, 0.0, false)]);
    for parts in [
        &[1.0, 4.0][..],
        &[0.25, 0.75, 3.5, 4.0],
        &[2.0, 2.0, 4.0],
        &[4.0, 4.0],
    ] {
        let mut steps = vec![(0.0, 3.0, 0.0, false)];
        steps.extend(
            parts
                .iter()
                .map(|&t| (t, if t == 4.0 { 1.0 } else { 3.0 }, 0.0, false)),
        );
        let (trace, region) = drive(&block, &steps);
        assert!(
            trace.last().unwrap().bit_eq(whole.0.last().unwrap()),
            "{parts:?}: {trace:?}"
        );
        assert_eq!(*region, *whole.1, "{parts:?}");
        // On the way the output is the same line, -2 + 1.5*t.
        for (y, (t, ..)) in trace.iter().zip(&steps) {
            assert!(y.bit_eq(&Value::Real(-2.0 + 1.5 * t)), "at {t}: {y:?}");
        }
    }
    // Off such a grid each part rounds: ten steps of 0.1 s of a gain of 1/3 stay within one
    // rounding a frame of the whole second.
    let third = IntegratorWithReset {
        k: 1.0 / 3.0,
        y_start: 0.0,
    };
    let steps: Vec<_> = (0..=10_u32)
        .map(|i| (f64::from(i) / 10.0, 1.0, 0.0, false))
        .collect();
    let (trace, _) = drive(&third, &steps);
    let y = real(trace.last().unwrap());
    assert!((y - 1.0 / 3.0).abs() <= 10.0 * f64::EPSILON, "{y:e}");
}

#[test]
fn a_region_copied_between_frames_continues_bit_for_bit() {
    // What a snapshot between two frames carries: the words and the accepted time. A gain of 1/3
    // and unequal steps, so every sum rounds.
    let block = block(1.0 / 3.0, 0.1);
    let steps = [
        (0.0, 0.7, 5.0, false),
        (0.3, -1.1, 5.0, false),
        (0.3, 2.3, 5.0, false),
        (1.1, 0.9, 5.0, true),
        (1.7, 0.4, 5.0, true),
        (2.9, 0.2, 5.0, false),
    ];
    let (trace, end) = drive(&block, &steps);
    for cut in 1..steps.len() {
        let (_, before) = drive(&block, &steps[..cut]);
        let mut region = Region::after(before.to_vec(), before.time());
        for (&(t, u, y_reset_in, trigger), want) in steps[cut..].iter().zip(&trace[cut..]) {
            let y = region.frame(&block, t, &inputs(u, y_reset_in, trigger), &NoopDiagnostics);
            assert!(y[0].bit_eq(want), "cut at frame {cut}, at {t}");
        }
        assert_eq!(region, end, "cut at frame {cut}");
    }
}

#[test]
fn the_advance_alone_moves_the_integral_and_nothing_else() {
    // The division of work the evaluator relies on: the advance reads the held word, not an
    // input, and the held word is the commit's to write.
    let block = block(2.0, 1.0);
    let mut region = init_region(&block);
    step(&block, &mut region, 0.0, &inputs(3.0, 0.0, true));
    let mut words = region.to_vec();
    block.advance_state(&region.ctx(0.5, &NoopDiagnostics), &mut words);
    assert_eq!(
        words,
        [4.0f64.to_bits(), 1, 3.0f64.to_bits()],
        "1 + 2*3*0.5; the trigger and the held input as they were"
    );
    let cx = region.ctx(0.5, &NoopDiagnostics);
    block.update_state(&cx, &inputs(8.0, 0.0, false), &mut words);
    assert_eq!(words, [4.0f64.to_bits(), 0, 3.0f64.to_bits()]);
    block.commit_state(&cx, &inputs(8.0, 0.0, false), &mut words);
    assert_eq!(words, [4.0f64.to_bits(), 0, 8.0f64.to_bits()]);
}
