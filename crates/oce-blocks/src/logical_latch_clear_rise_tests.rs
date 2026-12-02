//! `Latch` and `Toggle` clear on `clr`'s rise from its value before the frame, and that value
//! is `clr`'s `w` at the last frame: the cone with every pulse and sample false (issue #810).
//! It is not the cone's settled value `s`, nor `w or s`. A sample is true through the event
//! iteration of its instant and false straight after it, so a `clr` that a sample held true at
//! the last frame while its `w` had fallen is false before this frame, and rises again here.

use oce_model::{ParamTable, Value};

use super::{Block, Ctx, NoopDiagnostics, lookup};

/// One input's `(v, w, s)` at a frame.
type Three = (bool, bool, bool);

/// One frame of `Latch` or `Toggle` with `u` and `clr` as `(v, w, s)`: the output.
fn frame(block: &dyn Block, region: &mut [u64], initial: bool, u: Three, clr: Three) -> bool {
    use Value::Boolean as B;
    let inputs = [B(u.0), B(clr.0), B(u.1), B(u.2), B(clr.1), B(clr.2)];
    let diag = NoopDiagnostics;
    let cx = Ctx::new(0.0, &diag).with_initial(initial);
    let mut out = Vec::new();
    block.emit_from_state(&cx, &inputs, region, &mut |_, v| out.push(v));
    block.update_state(&cx, &inputs, region);
    matches!(out[0], Value::Boolean(true))
}

#[test]
fn a_clr_whose_w_fell_under_a_sample_rises_at_the_next_frame_and_clears_the_output() {
    // `clr = Xor(S, a)` with `S` a sample and `a` a level; `u` is `S` at the first frame and
    // false afterwards.
    //
    // Frame 0, the initial frame, an instant with `a` true: `u` goes `i, w, s = F, F, T` and
    // `clr` `T, T, F`. The initial equations give false; the step `w -> s` sets the output
    // (`u` rises with `clr` false). `clr`'s `w` is true.
    // Frame 1, an instant where `a` falls: `clr`'s `v` is `Xor(T, F) = T`, its `w`
    // `Xor(F, F) = F`, its `s` true. Before the frame `clr` was true (the stored `w`), so
    // nothing rises and the output holds. After the instant the sample falls and `clr` is
    // false: its `w`.
    // Frame 2, no instant, `a` rises: `clr` is `T, T, T`. Before it `clr` was false, so it
    // rises and clears. A block that stored `s`, or `w or s`, at frame 1 would read `clr` as
    // already true and keep the output set.
    let quiet = (false, false, false);
    let frames: [(Three, Three); 4] = [
        ((false, false, true), (true, true, false)),
        (quiet, (true, false, true)),
        (quiet, (true, true, true)),
        // Held true at the next frame, it is no rise: the output stays false.
        (quiet, (true, true, true)),
    ];
    for class in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        let block = (lookup(class).expect(class).make)(&ParamTable::default());
        // The outputs alone, before any stored word is looked at.
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        let outputs: Vec<bool> = frames
            .iter()
            .enumerate()
            .map(|(k, (u, clr))| frame(block.as_ref(), &mut region, k == 0, *u, *clr))
            .collect();
        assert_eq!(
            outputs,
            [true, true, false, false],
            "{class}: set at the instant, held, cleared by clr's rise from false"
        );
        // The words behind them: `clr`'s `w`, never its `s`.
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        let words: Vec<Vec<u64>> = frames
            .iter()
            .enumerate()
            .map(|(k, (u, clr))| {
                frame(block.as_ref(), &mut region, k == 0, *u, *clr);
                region.clone()
            })
            .collect();
        assert_eq!(words, [[1, 2], [1, 0], [0, 2], [0, 2]], "{class}");
    }
}

#[test]
fn a_clr_whose_w_stays_true_under_the_same_sample_does_not_rise_and_keeps_the_output() {
    // The control for the case above: `a` stays true at frame 1, so `clr` is `Xor(T, T) = F`
    // at the instant with `w` true, and true again at frame 2 with no instant. `clr` was true
    // before both frames: nothing rises and the output stays set.
    for class in ["CDL.Logical.Latch", "CDL.Logical.Toggle"] {
        let block = (lookup(class).expect(class).make)(&ParamTable::default());
        let mut region = vec![0u64; block.state_len()];
        block.init_state(&mut region, &ParamTable::default());
        let quiet = (false, false, false);
        assert!(frame(
            block.as_ref(),
            &mut region,
            true,
            (false, false, true),
            (true, true, false)
        ));
        assert!(frame(
            block.as_ref(),
            &mut region,
            false,
            quiet,
            (false, true, false)
        ));
        assert_eq!(region, [1, 2], "{class}");
        assert!(
            frame(
                block.as_ref(),
                &mut region,
                false,
                quiet,
                (true, true, true)
            ),
            "{class}: clr true before the frame does not clear"
        );
    }
}
