//! The state column of a recording: the class's state words after the frame commits, without
//! its previous-time words.
//!
//! An output that passes through a threshold hides a small error of the step; the accumulated
//! time behind it does not. So every line also carries the block's state words, read after the
//! frame, in both execution modes.
//!
//! # How the words are read
//!
//! Through the facade's durable snapshot, [`Engine::state_snapshot`], which is public API; no
//! surface was added for this. The snapshot's body ends with the state words: a `u64` count,
//! that many little-endian `u64` words, a `u32` zero, then the 16-byte checksum. Each case's
//! model holds one block, so those words are the block's state region, in order. The count is
//! found from the end (the largest `n` whose count field reads `n`) and then checked: every
//! word [`clock_words`] names must equal the frame's time, which is what a previous-time word
//! holds after a frame.
//!
//! # What is written
//!
//! `s:` and the kept words as 16 hex digits each, comma-separated: a Real word's bits, and for
//! a Boolean or Integer word its value (the facade does not expose a word's kind, and the hex of
//! such a word is its value). A state of more than 32 kept words (`Reals.MovingAverage`'s
//! window) is written as its first eight words, then `+`, the count, `:` and the FNV-1a 64-bit
//! hash of all kept words as little-endian bytes.
//!
//! # When the previous-time words retire
//!
//! The words [`clock_words`] names are left out, so a class that no longer stores them writes
//! the same column: the other words keep their order. The step that retires a class's words
//! (issues #1231 and #1232) empties that class's entry here and changes no recording. The
//! Logical family and `Integers.Stage` have retired theirs (issue #1231).

use super::*;

/// The indices of the case's previous-time words in its block's state region.
fn clock_words(case: &Case) -> &'static [usize] {
    let derivative_only = case.name.ends_with("_pd");
    match case.class {
        // These store no previous time (issue #1231). Their entries were `[1]` for the first
        // three, `[2]` for the two holds, `[4]`, `[1, 5, 9, 13, 17]` and `[7]`; their
        // recordings did not change when the entries were emptied.
        "Logical.Timer"
        | "Logical.TimerAccumulating"
        | "Logical.TrueDelay"
        | "Logical.TrueFalseHold"
        | "Logical.TrueHoldWithReset"
        | "Logical.VariablePulse"
        | "Logical.Proof"
        | "Integers.Stage" => &[],
        "Reals.IntegratorWithReset" | "Reals.Derivative" | "Reals.LimitSlewRate" => &[1],
        "Reals.Ramp" | "Reals.MovingAverage" => &[2],
        "Reals.PID" | "Reals.PIDWithReset" if derivative_only => &[0],
        "Reals.PID" | "Reals.PIDWithReset" => &[1],
        other => panic!("{other}: no previous-time words listed"),
    }
}

/// The block's state words after the frame at `time`, without its previous-time words.
pub(super) fn kept(engine: &Engine, case: &Case, time: f64) -> Vec<u64> {
    let snapshot = engine
        .state_snapshot()
        .unwrap_or_else(|error| panic!("{}: a snapshot after a frame: {error:?}", case.name));
    let bytes = snapshot.as_bytes();
    // The words end before the `u32` zero and the 16-byte checksum.
    let end = bytes.len() - 16 - 4;
    let field = |back: usize| {
        let at = end - 8 * back;
        u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"))
    };
    let count = (0..end / 8)
        .rev()
        .find(|&count| field(count + 1) == count as u64)
        .unwrap_or_else(|| panic!("{}: no state-word count in the snapshot", case.name));
    let words: Vec<u64> = (0..count).map(|word| field(count - word)).collect();
    let clock = clock_words(case);
    for &word in clock {
        assert_eq!(
            words.get(word).copied(),
            Some(time.to_bits()),
            "{}: state word {word} of {count} is not the frame's time",
            case.name
        );
    }
    (0..count)
        .filter(|word| !clock.contains(word))
        .map(|word| words[word])
        .collect()
}

/// The state column of one recorded line.
pub(super) fn column(engine: &Engine, case: &Case, time: f64) -> String {
    let words = kept(engine, case, time);
    let hex = |words: &[u64]| {
        words
            .iter()
            .map(|word| format!("{word:016x}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    if words.len() <= 32 {
        return format!("s:{}", hex(&words));
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in words.iter().flat_map(|word| word.to_le_bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("s:{}+{}:{hash:016x}", hex(&words[..8]), words.len())
}
