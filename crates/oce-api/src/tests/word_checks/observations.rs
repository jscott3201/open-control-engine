//! Private callbacks for the histories also run by the grouped facade binary.
use crate::Engine;
use oce_graph::blob::Executable;

pub(super) fn catalog_matches(left: &Engine, right: &Engine, _: &crate::FrameSlots) -> bool {
    state(left) == state(right)
}

pub(super) fn state(engine: &Engine) -> &[u64] {
    engine.verification_words()
}

pub(super) fn before_retry(engine: &Engine) -> Vec<u64> {
    let words = state(engine);
    assert_eq!(words.len(), 7);
    assert_eq!(words[1], 1.0_f64.to_bits(), "Stage's deadline");
    words.to_vec()
}

pub(super) fn latched(engine: &Engine) {
    assert_eq!(state(engine)[6], 1);
}

pub(super) fn entry(engine: &Engine, executable: &Executable<'_>) {
    assert_eq!(state(engine), executable.state_words());
}

pub(super) type Block = Vec<u64>;

pub(super) fn block(engine: &Engine, offset: usize, len: usize) -> Block {
    state(engine)[offset..offset + len].to_vec()
}

/// Use the actual live image for transfer, after checking the independent oracle.
pub(super) fn stage<'a>(engine: &'a Engine, expected: &'a [u64]) -> &'a [u64] {
    assert_eq!(state(engine), expected);
    state(engine)
}
