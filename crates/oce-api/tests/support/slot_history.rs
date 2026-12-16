//! Shared catalog history for public receipt and private word checks.
use super::{
    blob_corpus::{FIXTURES, fixture_bytes},
    dual_entry::{DualEntry, Outcome},
    frame_schedule::{TICKS, input_value, time_at},
};
use oce_api::{FrameSlots, Value};
/// Frame `k`'s values in slot order, from the map's own definitions.
pub(crate) fn frame(slots: &FrameSlots, k: u32) -> Vec<Value> {
    slots
        .inputs()
        .iter()
        .enumerate()
        .map(|(slot, d)| input_value(d.value_type, d.min.as_ref(), d.max.as_ref(), slot, k))
        .collect()
}

/// The snapshot-byte comparison interval, in frames; `TICKS` is a multiple of it.
const SNAPSHOT_EVERY: u32 = 16;

#[allow(clippy::print_stdout, reason = "report the catalog coverage totals")]
pub(crate) fn both_entries_agree_bit_for_bit_after_every_frame_of_every_fixture() {
    assert_eq!(
        TICKS % SNAPSHOT_EVERY,
        0,
        "the last frame is snapshot-compared"
    );
    let mut frames = 0;
    let mut warned = 0;
    for name in FIXTURES {
        let mut dual = DualEntry::load(&fixture_bytes(name));
        dual.compare_state()
            .unwrap_or_else(|error| panic!("{name}: after load: {error}"));
        let mut outputs_moved = false;
        let mut first: Option<Vec<Value>> = None;
        for k in 0..TICKS {
            let values = frame(&dual.slots, k);
            match dual.step(time_at(k), &values) {
                Ok(Outcome::Accepted {
                    sequence,
                    outputs,
                    warnings,
                }) => {
                    assert_eq!(sequence, u64::from(k) + 1, "{name}: tick {k}");
                    warned += warnings;
                    match &first {
                        None => first = Some(outputs),
                        Some(first) => {
                            outputs_moved |= first.iter().zip(&outputs).any(|(a, b)| !a.bit_eq(b));
                        }
                    }
                }
                Ok(Outcome::Refused(error)) => panic!("{name}: tick {k}: refused {error}"),
                Err(error) => panic!("{name}: tick {k}: {error}"),
            }
            // Snapshot bytes every sixteenth frame and after the last (160 = 10 * 16).
            if k % SNAPSHOT_EVERY == SNAPSHOT_EVERY - 1 {
                dual.compare_state()
                    .unwrap_or_else(|error| panic!("{name}: tick {k}: {error}"));
            }
            frames += 1;
        }
        // The eleven fixed-limit economizer fixtures have no boundary input, so their outputs are
        // constant by construction; every other fixture's outputs must move.
        assert!(
            outputs_moved || dual.slots.inputs().is_empty(),
            "{name}: no output ever moved"
        );
    }
    assert_eq!(frames, 46 * TICKS);
    println!("dual-entry equivalence: {frames} frames, {warned} warnings, all bit-identical");
}
