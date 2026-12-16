//! Public callbacks for shared histories. Snapshots compare as opaque bytes.
use oce_api::{Engine, Value};
use oce_graph::blob::Executable;

// Compare latest public values independently of the receipts. The shared driver
// compares durable snapshots at restore and at the end of each continuation.
pub(super) fn catalog_matches(left: &Engine, right: &Engine, slots: &oce_api::FrameSlots) -> bool {
    slots.outputs().iter().all(|path| {
        left.get_output(path)
            .unwrap()
            .bit_eq(&right.get_output(path).unwrap())
    })
}

pub(super) fn state(engine: &Engine) -> Vec<u8> {
    engine.state_snapshot().unwrap().into_bytes()
}

pub(super) fn before_retry(engine: &Engine) -> Vec<u8> {
    state(engine)
}

pub(super) fn latched(engine: &Engine) {
    let slots = engine.frame_slots().unwrap();
    assert!(
        engine
            .get_output(&slots.outputs()[0])
            .unwrap()
            .bit_eq(&Value::Integer(2))
    );
}

pub(super) fn entry(engine: &Engine, executable: &Executable<'_>) {
    let slots = engine.frame_slots().unwrap();
    assert!(
        slots
            .outputs()
            .iter()
            .map(String::as_str)
            .eq(executable.outputs().iter().map(|o| o.path))
    );
}

// Permutations preserve per-block widths, but offsets can move.
pub(super) type Block = usize;

pub(super) fn block(_: &Engine, _: usize, len: usize) -> Block {
    len
}

/// Stage mutation fixtures use the independently executed embedded entry image.
pub(super) fn stage<'a>(_: &Engine, expected: &'a [u64]) -> &'a [u64] {
    expected
}
