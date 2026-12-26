//! The state column of a recording: the class's state words after the frame commits.
//!
//! An output that passes through a threshold hides a small error of the step; the accumulated
//! time behind it does not. So every line also carries the block's state words, read after the
//! frame, in both execution modes.
//!
//! # How the words are read
//!
//! Through the facade's durable snapshot, [`Engine::state_snapshot`], which is public API; no
//! surface was added for this. The snapshot's body ends with the state words: a `u64` count,
//! that many little-endian `u64` words, the skipped total (eight bytes, `+0.0`), a `u32` zero,
//! then the 16-byte checksum. Each case's model holds one block, so those words are the block's
//! state region, in order. Their number comes from the compiled blob's summary
//! ([`oce_api::inspect_blob`]) and is checked against the count field in front of them.
//!
//! # What is written
//!
//! `s:` and the words as 16 hex digits each, comma-separated: a Real word's bits, and for
//! a Boolean or Integer word its value (the facade does not expose a word's kind, and the hex of
//! such a word is its value). A state of more than 32 words (`Reals.MovingAverage`'s
//! window) is written as its first eight words, then `+`, the count, `:` and the FNV-1a 64-bit
//! hash of all words as little-endian bytes.
//!
//! # The previous-time words
//!
//! The recordings were made while each class still stored the time of its last frame, with those
//! words left out of this column, so that a class that stopped storing them would write the same
//! column: the other words kept their order. Every class has now stopped (issues #1231 and
//! #1232), so nothing is left out any more, and no recording changed when the words went. The
//! held inputs that `IntegratorWithReset` and `MovingAverage` (issue #1212) and `Derivative`,
//! `LimitSlewRate` and `Ramp` (issue #1213) have stored since are in the column like any other
//! word.

use super::*;

/// The block's state words after a frame.
fn words(engine: &Engine, case: &Case) -> Vec<u64> {
    let name = case.name;
    let snapshot = engine
        .state_snapshot()
        .unwrap_or_else(|error| panic!("{name}: a snapshot after a frame: {error:?}"));
    let bytes = snapshot.as_bytes();
    let blob = engine.compile_blob().expect("a blob").bytes;
    let instances = oce_api::inspect_blob(&blob).expect("a summary").instances;
    assert_eq!(instances.len(), 1, "{name}: one block");
    let count = instances[0].state_words as usize;
    // The words end before the skipped total, the `u32` zero and the 16-byte checksum.
    let end = bytes.len() - 16 - 4 - 8;
    assert_eq!(
        bytes[end..end + 12],
        [0; 12],
        "{name}: total and zero field"
    );
    let field = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"));
    let start = end - 8 * count;
    assert_eq!(field(start - 8), count as u64, "{name}: the count field");
    (0..count).map(|word| field(start + 8 * word)).collect()
}

/// The state column of one recorded line.
pub(super) fn column(engine: &Engine, case: &Case) -> String {
    let words = words(engine, case);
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
