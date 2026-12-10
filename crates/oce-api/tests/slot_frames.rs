//! The slot-indexed execute entry against the named path over the whole G36 corpus (issue #444).
//!
//! * **Dual-entry equivalence.** For each of the 46 catalog fixtures the 160-frame schedule of
//!   `oce-graph`'s `tests/support/frame_schedule.rs` (the schedule whose run digests
//!   `blob_frame_digests.tsv` pins for the facade and the blob entry) runs through
//!   `prepare_frame`/`execute_frame` on one load and `execute_slots` on another. After every frame
//!   both must report the same sequence, time bits, output identities, output bits and warnings,
//!   and hold identical raw state words and latest outputs; every sixteenth frame (the last
//!   included) the durable state snapshot bytes must be identical too (`support/dual_entry.rs`).
//!   The private `blob_dual_path_tests.rs` compares the whole `RunState` after every frame. Bad
//!   frames between good ones are in `slot_frame_refusals.rs`.
//! * **Slot order is the blob's I/O order.** The map's input and output paths equal the
//!   compiled-schedule blob's I/O tables, entry for entry.
//! * **Allocation census.** Once the map exists, every one of the 160 frames of every fixture, values
//!   built beforehand, is measured in its own region on a fresh load, after a counter positive
//!   control. A frame that grows no warning record must allocate zero times and zero bytes; a frame
//!   that does (more warnings, or longer text, than any earlier frame) is bounded and counted, and
//!   exactly one such frame is expected per fixture that warns at all. `allocation-counter`'s
//!   counters are local to the measuring thread. The census prints per-fixture rows, which the PR
//!   pastes.

#![allow(clippy::print_stdout)] // The census table is the evidence the PR pastes.

// Shared helpers, declared once for this binary in its root `facade_allocation_census.rs`:
// `support/blob_corpus.rs`, `support/dual_entry.rs`
// and `../../oce-graph/tests/support/frame_schedule.rs`.
use crate::blob_corpus;
use crate::dual_entry;
use crate::frame_schedule;

use std::hint::black_box;

use allocation_counter::measure;
use blob_corpus::{FIXTURES, fixture_bytes, fixture_names_on_disk, load};
use dual_entry::{DualEntry, Outcome};
use frame_schedule::{TICKS, input_value, time_at};
use oce_api::{FrameSlots, Value};

/// Frame `k`'s values in slot order, from the map's own definitions.
fn frame(slots: &FrameSlots, k: u32) -> Vec<Value> {
    slots
        .inputs()
        .iter()
        .enumerate()
        .map(|(slot, d)| input_value(d.value_type, d.min.as_ref(), d.max.as_ref(), slot, k))
        .collect()
}

#[test]
fn the_corpus_is_the_46_catalog_fixtures() {
    let on_disk: Vec<String> = fixture_names_on_disk()
        .into_iter()
        .filter(|name| name != "member_list_interface")
        .collect();
    let mut listed: Vec<&str> = FIXTURES.to_vec();
    listed.sort_unstable();
    assert_eq!(on_disk, listed);
    assert_eq!(listed.len(), 46);
}

/// The snapshot-byte comparison interval, in frames; `TICKS` is a multiple of it.
const SNAPSHOT_EVERY: u32 = 16;

#[test]
fn both_entries_agree_bit_for_bit_after_every_frame_of_every_fixture() {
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

#[test]
fn slot_order_is_the_compiled_blob_io_order() {
    for name in FIXTURES {
        let engine = load(name);
        let slots = engine.frame_slots().unwrap();
        let blob = engine.compile_blob().unwrap();
        let executable = oce_graph::blob::Executable::from_blob(&blob.bytes).unwrap();
        let blob_inputs: Vec<&str> = executable.inputs().iter().map(|i| i.path).collect();
        let slot_inputs: Vec<&str> = slots.inputs().iter().map(|d| d.path.as_str()).collect();
        assert_eq!(blob_inputs, slot_inputs, "{name}: inputs");
        let blob_outputs: Vec<&str> = executable.outputs().iter().map(|o| o.path).collect();
        let slot_outputs: Vec<&str> = slots.outputs().iter().map(String::as_str).collect();
        assert_eq!(blob_outputs, slot_outputs, "{name}: outputs");
        for (slot, path) in slot_inputs.iter().enumerate() {
            assert_eq!(slots.input_slot(path), Some(slot), "{name}: {path}");
            assert_eq!(slots.output_slot(path), None, "{name}: {path}");
        }
        for (slot, path) in slot_outputs.iter().enumerate() {
            assert_eq!(slots.output_slot(path), Some(slot), "{name}: {path}");
            assert_eq!(slots.input_slot(path), None, "{name}: {path}");
        }
        assert_eq!(slots.input_slot(""), None);
        assert_eq!(slots.input_slot("urn:not-an-input"), None);
    }
}

/// The most warnings a frame may report; the census's length buffer is reserved to it up front.
const MAX_WARNINGS_PER_FRAME: usize = 64;

#[test]
fn the_slot_entry_allocates_nothing_per_frame_once_the_map_exists() {
    let positive = measure(|| {
        black_box(vec![0_u8; 64]);
    });
    assert_eq!(positive.count_total, 1, "the counter observes allocations");

    println!(
        "fixture\tinputs\toutputs\tframes\tmap allocations\twarnings\t\
         record-growing frames\tallocations on them\tallocations on all other frames"
    );
    let (mut all_frames, mut quiet_total, mut growing_total) = (0_u64, 0_u64, 0_u64);
    let mut warning_fixtures = 0_u64;
    for name in FIXTURES {
        let mut engine = load(name);
        let mut slots = None;
        let map = measure(|| slots = Some(engine.frame_slots().unwrap()));
        let slots = slots.unwrap();
        let frames: Vec<(f64, Vec<Value>)> =
            (0..TICKS).map(|k| (time_at(k), frame(&slots, k))).collect();
        // Per warning-record index, the longest source and message seen so far: a frame that stays
        // within them reuses every record in place.
        let mut held: Vec<(usize, usize)> = Vec::new();
        let mut lengths: Vec<(usize, usize)> = Vec::with_capacity(MAX_WARNINGS_PER_FRAME);
        let (mut warnings, mut growing, mut on_growing, mut on_quiet) = (0, 0, 0, 0);
        for (k, (time, values)) in frames.iter().enumerate() {
            lengths.clear();
            let mut sequence = 0;
            let census = measure(|| {
                let frame = engine.execute_slots(&slots, *time, values).unwrap();
                black_box(frame.outputs().count());
                for event in frame.diagnostics().iter().take(MAX_WARNINGS_PER_FRAME) {
                    lengths.push((event.block.len(), event.message.len()));
                }
                sequence = frame.sequence();
            });
            assert_eq!(sequence, k as u64 + 1, "{name}");
            assert!(lengths.len() < MAX_WARNINGS_PER_FRAME, "{name}: frame {k}");
            warnings += lengths.len();
            let grows = lengths
                .iter()
                .enumerate()
                .any(|(index, &(block, message))| {
                    held.get(index)
                        .is_none_or(|&(b, m)| block > b || message > m)
                });
            for (index, &(block, message)) in lengths.iter().enumerate() {
                match held.get_mut(index) {
                    Some(record) => *record = (record.0.max(block), record.1.max(message)),
                    None => held.push((block, message)),
                }
            }
            if grows {
                // At most: the record vector's geometric regrowths up to this frame's count, and
                // a source and a message buffer per record.
                let records = lengths.len() as u64;
                let bound =
                    2 * records + u64::from(records.next_power_of_two().trailing_zeros()) + 1;
                assert!(
                    census.count_total <= bound,
                    "{name}: frame {k}: {} allocations for {records} warnings (bound {bound})",
                    census.count_total
                );
                growing += 1;
                on_growing += census.count_total;
                println!(
                    "{name} frame {k}: {} allocations / {} bytes",
                    census.count_total, census.bytes_total
                );
            } else {
                assert_eq!(census.count_total, 0, "{name}: frame {k}: {census:?}");
                assert_eq!(census.bytes_total, 0, "{name}: frame {k}: {census:?}");
                on_quiet += census.count_total;
            }
        }
        println!(
            "{name}\t{}\t{}\t{TICKS}\t{}\t{warnings}\t{growing}\t{on_growing}\t{on_quiet}",
            slots.inputs().len(),
            slots.outputs().len(),
            map.count_total,
        );
        all_frames += u64::from(TICKS);
        quiet_total += on_quiet;
        growing_total += growing;
        warning_fixtures += u64::from(warnings > 0);
    }
    println!(
        "total: {all_frames} frames across {} fixtures; {growing_total} frames grew a warning \
         record; {quiet_total} allocations on the other {} frames",
        FIXTURES.len(),
        all_frames - growing_total
    );
    assert_eq!(quiet_total, 0);
    // The corpus's warnings repeat their first frame's records: each fixture that warns grows its
    // records once, on its first warning frame, and never again.
    assert!(warning_fixtures > 0, "the census exercises warning records");
    assert_eq!(growing_total, warning_fixtures);
}

/// Two independently driven Asserts share the exact same message. Only the local index
/// and the authored path can distinguish their warnings.
fn paired_asserts(east: &str, west: &str, reverse: bool) -> Vec<u8> {
    use serde_json::json;
    let order = if reverse { [west, east] } else { [east, west] };
    let mut graph = vec![json!({
        "@id":"urn:pair", "@type":"S231:Block",
        "S231:containsBlock": order.map(|id| json!({"@id":id})),
        "S231:hasInput":[{"@id":"urn:e"},{"@id":"urn:w"}]
    })];
    for (id, input) in [(east, "urn:e"), (west, "urn:w")] {
        let port = format!("{id}.u");
        let message = format!("{id}.message");
        graph.extend([
            json!({"@id":id, "@type":"http://example.org#Buildings.Controls.OBC.CDL.Utilities.Assert",
                "S231:hasInput":{"@id":port}, "S231:hasParameter":{"@id":message}}),
            json!({"@id":port, "@type":"S231:BooleanInput", "S231:isOfDataType":{"@id":"S231:Boolean"}}),
            json!({"@id":message, "@type":"S231:Parameter", "S231:isOfDataType":{"@id":"S231:String"}, "S231:value":"\"alarm\""}),
            json!({"@id":input, "@type":"S231:BooleanInput", "S231:isOfDataType":{"@id":"S231:Boolean"}, "S231:isConnectedTo":{"@id":port}}),
        ]);
    }
    serde_json::to_vec(&json!({"@context":{"S231":"http://data.ashrae.org/S231#"}, "@graph":graph}))
        .unwrap()
}

#[test]
fn identical_warnings_keep_their_own_map_across_reorder_and_reload() {
    let mut engine = oce_api::Engine::new();
    let mut retained = Vec::new();
    for reverse in [false, true] {
        engine
            .load_cxf(&paired_asserts("urn:east", "urn:west", reverse))
            .unwrap();
        let plan = engine
            .prepare_frame(
                0.0,
                &[
                    ("urn:e", Value::Boolean(false)),
                    ("urn:w", Value::Boolean(false)),
                ],
            )
            .unwrap();
        let frame = engine.execute_frame(plan).unwrap();
        let slots = engine.frame_slots().unwrap();
        retained.push((reverse, frame, slots));
    }
    for (reverse, frame, _) in &retained {
        let paths = if *reverse {
            ["urn:west", "urn:east"]
        } else {
            ["urn:east", "urn:west"]
        };
        assert_eq!(frame.diagnostics().len(), paths.len());
        for (i, (row, path)) in frame.diagnostics().iter().zip(paths).enumerate() {
            assert_eq!(row.block_index, i as u32);
            assert_eq!(row.code, oce_api::RuntimeWarningCode::AssertConditionFalse);
            assert_eq!(row.message, "alarm");
            assert_eq!(frame.instance_path(row.block_index), Some(path));
        }
        assert_eq!(frame.instance_path(u32::MAX), None);
    }
    assert!(matches!(
        engine.execute_slots(
            &retained[0].2,
            0.0,
            &[Value::Boolean(false), Value::Boolean(false)]
        ),
        Err(oce_api::OcError::StalePreparedFrame)
    ));
    let blob = engine.compile_blob().unwrap();
    let decoded = oce_graph::blob::decode(&blob.bytes).unwrap();
    assert!(
        decoded
            .model
            .blocks
            .iter()
            .all(|b| b.instance_iri.is_none())
    );
    // A blob digest alone cannot select even between two maps for byte-identical blobs.
    engine
        .load_cxf(&paired_asserts("urn:other:east", "urn:west", true))
        .unwrap();
    assert_eq!(blob.bytes, engine.compile_blob().unwrap().bytes);
    let slots = engine.frame_slots().unwrap();
    let current = engine
        .execute_slots(&slots, 0.0, &[Value::Boolean(false), Value::Boolean(false)])
        .unwrap();
    assert_eq!(current.instance_path(1), Some("urn:other:east"));
    assert_eq!(retained[1].1.instance_path(1), Some("urn:east"));
}

#[test]
fn alternating_long_authored_paths_do_not_grow_slot_warning_records() {
    let east = format!("urn:{}", "e".repeat(2048));
    let west = format!("urn:{}", "w".repeat(4096));
    let mut engine = oce_api::Engine::new();
    engine
        .load_cxf(&paired_asserts(&east, &west, false))
        .unwrap();
    let slots = engine.frame_slots().unwrap();
    for k in 0..32 {
        let west_warns = k % 2 == 1;
        let values = [Value::Boolean(west_warns), Value::Boolean(!west_warns)];
        let expected = if west_warns { &west } else { &east };
        let allocations = measure(|| {
            let frame = engine.execute_slots(&slots, 0.0, &values).unwrap();
            let [row] = frame.diagnostics() else {
                panic!("one warning")
            };
            assert_eq!(
                frame.instance_path(row.block_index),
                Some(expected.as_str())
            );
        });
        if k == 0 {
            println!(
                "alternating long paths: first frame {} allocations / {} bytes",
                allocations.count_total, allocations.bytes_total
            );
        } else {
            assert_eq!((allocations.count_total, allocations.bytes_total), (0, 0));
        }
    }
}
