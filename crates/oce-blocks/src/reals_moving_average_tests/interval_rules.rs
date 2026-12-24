//! The rules of `docs/design/block-wise-hold.md` §1 on `CDL.Reals.MovingAverage`: what the first
//! frame, a zero step and a non-finite held value do to each state word, one interval against the
//! same interval in parts, and an input that no longer feeds through. The class has no reset.

use oce_model::{ParamTable, Value};

use super::{
    CapturingDiagnostics, HEAD_WORD, LEN_WORD, META_WORDS, drive, emit_real, init_region, real,
    tick, tick_with_diag,
};
use crate::tests::clocked_region::Region;
use crate::{Block, MovingAverage, NoopDiagnostics};

const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
const MU_WORD: usize = 0;
const T_START_WORD: usize = 1;
const HELD_U_WORD: usize = 5;

#[test]
fn the_first_frame_emits_zero_and_holds_the_input_from_any_start_time() {
    for start in [-40.0, 0.0, 1.7e9] {
        let block = MovingAverage { delta: 4.0 };
        let mut region = init_region(&block);
        // Whatever `u` is: the window holds nothing yet, and `u` starts to count from here.
        for u in [3.0, -1e300, f64::INFINITY] {
            assert_eq!(real(&emit_real(&block, &region, start, u)).to_bits(), 0);
        }
        let y = real(&tick(&block, &mut region, start, 3.0));
        assert_eq!(y.to_bits(), 0, "from {start}");
        assert_eq!(region[MU_WORD], 0);
        assert_eq!(region[T_START_WORD], start.to_bits());
        assert_eq!(region[HELD_U_WORD], 3.0f64.to_bits());
        // One checkpoint: the start, where the integral is 0.
        let capacity = (region.len() - META_WORDS) / 2;
        assert_eq!((region[HEAD_WORD], region[LEN_WORD]), (0, 1));
        assert_eq!(region[META_WORDS], start.to_bits());
        assert_eq!(region[META_WORDS + capacity], 0);
        // The next frame shows it: 3*2 over 2 s of warm-up.
        let y = real(&tick(&block, &mut region, start + 2.0, 100.0));
        assert_eq!(y.to_bits(), (6.0f64 / (2.0 + 1e-3)).to_bits());
    }
}

#[test]
fn the_output_does_not_read_the_input_of_its_own_frame() {
    let block = MovingAverage { delta: 2.0 };
    let (_, region) = drive(&block, &[(0.0, 1.0), (1.0, 4.0), (2.5, 2.0)]);
    let y = emit_real(&block, &region, 3.0, 0.0);
    for u in [-1e9, 7.0, f64::NAN, f64::NEG_INFINITY] {
        assert!(y.bit_eq(&emit_real(&block, &region, 3.0, u)), "u {u}");
    }
    // The window [1, 3] holds 4 over 1.5 s and 2 over 0.5 s.
    assert_eq!(real(&y).to_bits(), 3.5f64.to_bits());
}

#[test]
fn a_zero_step_keeps_every_word_but_the_held_input() {
    let block = MovingAverage { delta: 1.0 };
    let diag = CapturingDiagnostics::default();
    let mut region = init_region(&block);
    let mut y = 0.0;
    for (t, u) in [(0.0, 2.0), (0.3, 5.0), (0.7, -1.0), (1.6, 0.5)] {
        y = real(&tick_with_diag(&block, &mut region, t, u, &diag));
    }
    let before = region.clone();
    for _ in 0..3 {
        let again = real(&tick_with_diag(&block, &mut region, 1.6, 0.5, &diag));
        assert_eq!(again.to_bits(), y.to_bits());
        assert_eq!(*region, *before, "every word, bit for bit");
    }
    tick_with_diag(&block, &mut region, 1.6, 8.0, &diag);
    let mut replaced = before.to_vec();
    replaced[HELD_U_WORD] = 8.0f64.to_bits();
    assert_eq!(*region, replaced);
    block.validate_state(&region, 1.6, 1.6).unwrap();
    assert!(diag.events.borrow().is_empty(), "no checkpoint is stored");
}

#[test]
fn a_negative_zero_time_after_zero_stores_nothing_and_the_state_restores() {
    // A step of `-0.0 - 0.0` is zero by value. The newest checkpoint then keeps the time `+0.0`
    // while the driver's last accepted time is `-0.0`: the validator compares them by value.
    let block = MovingAverage { delta: 1.0 };
    for (first, second) in [(0.0, -0.0), (-0.0, 0.0)] {
        let mut region = init_region(&block);
        tick(&block, &mut region, first, 2.0);
        let before = region.clone();
        tick(&block, &mut region, second, 2.0);
        assert_eq!(*region, *before);
        block.validate_state(&region, second, second).unwrap();
        let y = real(&tick(&block, &mut region, 1.0, 0.0));
        assert_eq!(y.to_bits(), 2.0f64.to_bits());
    }
}

#[test]
fn a_non_finite_held_input_is_canonical_and_stays_in_the_integral() {
    // The integral keeps a non-finite interval for good, as an unbounded Modelica integral does;
    // checked execution refuses the frame that supplies the value.
    let payload = f64::from_bits(0xfff8_0000_dead_beef);
    for (u, held) in [
        (payload, CANONICAL_NAN),
        (f64::INFINITY, f64::INFINITY.to_bits()),
        (f64::NEG_INFINITY, f64::NEG_INFINITY.to_bits()),
    ] {
        let block = MovingAverage { delta: 1.0 };
        let mut region = init_region(&block);
        tick(&block, &mut region, 0.0, 1.0);
        // The frame that supplies it shows the mean up to its own time.
        let y = real(&tick(&block, &mut region, 1.0, u));
        assert_eq!(y.to_bits(), 1.0f64.to_bits());
        assert_eq!(region[HELD_U_WORD], held);
        let y = real(&tick(&block, &mut region, 1.5, 1.0));
        assert_eq!(region[MU_WORD], held);
        assert_eq!(y.to_bits(), held);
        // Once the window has moved past the interval, both ends of it are non-finite.
        let y = real(&tick(&block, &mut region, 9.0, 1.0));
        assert_eq!(y.to_bits(), CANONICAL_NAN);
        let capacity = (region.len() - META_WORDS) / 2;
        let stored = &region[META_WORDS + capacity..];
        assert!(
            stored
                .iter()
                .all(|&word| { !f64::from_bits(word).is_nan() || word == CANONICAL_NAN }),
            "every stored NaN has the canonical bits"
        );
    }
}

#[test]
fn one_interval_equals_the_same_interval_in_parts_with_the_input_held() {
    // Exact on this grid: `mu` is linear while `u` is held, so frames in between add checkpoints
    // on the line and the mean at the end is the same, in warm-up and past the first window.
    for (delta, end) in [(8.0, 4.0), (4.0, 4.0), (1.0, 4.0)] {
        let block = MovingAverage { delta };
        let start = [(0.0, -2.0), (1.0, 6.0)];
        let mean = |times: &[f64]| {
            let mut steps = start.to_vec();
            steps.extend(times.iter().map(|&t| (t, 6.0)));
            let (trace, region) = drive(&block, &steps);
            block.validate_state(&region, end, end).unwrap();
            (trace.last().unwrap().clone(), region[MU_WORD])
        };
        let whole = mean(&[end]);
        assert_eq!(whole.1, 16.0f64.to_bits());
        for parts in [
            &[2.0, 3.0, 4.0][..],
            &[1.25, 3.75, 4.0],
            &[2.5, 2.5, 4.0, 4.0],
        ] {
            let split = mean(parts);
            assert!(whole.0.bit_eq(&split.0), "delta {delta}, {parts:?}");
            assert_eq!(whole.1, split.1);
        }
    }
}

#[test]
fn a_region_copied_between_frames_continues_bit_for_bit() {
    // In warm-up, past the first window and at a repeated time, on steps whose sums round.
    let block = MovingAverage { delta: 0.7 };
    let steps = [
        (0.1, 0.7),
        (0.4, -1.1),
        (0.4, 2.3),
        (0.9, 0.9),
        (1.2, 0.4),
        (2.9, 0.2),
        (3.0, 0.1),
    ];
    let (whole, end) = drive(&block, &steps);
    for cut in 1..steps.len() {
        let (_, before) = drive(&block, &steps[..cut]);
        let mut region = Region::after(before.to_vec(), before.time());
        for (&(t, u), want) in steps[cut..].iter().zip(&whole[cut..]) {
            assert!(tick(&block, &mut region, t, u).bit_eq(want), "cut {cut}");
        }
        assert_eq!(region, end, "cut at frame {cut}");
    }
}

#[test]
fn the_advance_stores_the_checkpoint_and_the_commit_only_the_held_input() {
    let block = MovingAverage { delta: 10.0 };
    let mut region = init_region(&block);
    tick(&block, &mut region, 0.0, 3.0);
    let cx = region.ctx(2.0, &NoopDiagnostics);
    let mut words = region.to_vec();
    block.advance_state(&cx, &mut words);
    let capacity = (words.len() - META_WORDS) / 2;
    let mut want = region.to_vec();
    want[MU_WORD] = 6.0f64.to_bits();
    want[LEN_WORD] = 2;
    want[META_WORDS + 1] = 2.0f64.to_bits();
    want[META_WORDS + capacity + 1] = 6.0f64.to_bits();
    assert_eq!(words, want);
    let inputs = [Value::Real(-7.0)];
    block.update_state(&cx, &inputs, &mut words);
    assert_eq!(words, want, "nothing is left for the update");
    block.commit_state(&cx, &inputs, &mut words);
    want[HELD_U_WORD] = (-7.0f64).to_bits();
    assert_eq!(words, want);
    // The seeded state is all zeros: `mu`, the start, the ring and the held input.
    let mut seeded = vec![1; block.state_len()];
    block.init_state(&mut seeded, &ParamTable::default());
    assert!(seeded.iter().all(|&word| word == 0));
}
