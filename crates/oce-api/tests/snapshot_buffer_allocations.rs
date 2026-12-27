//! What a capture costs a host that keeps its checkpoint and its buffer, and what a refused
//! snapshot costs, counted in allocations and never in time (issue #1261, `TESTING.md`).

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, EngineStateError, EngineStateSnapshot, ExecutionMode, Value};

use crate::state_engine_version::snapshot_bytes::{BODY_LENGTH_FIELD, TRAILER_BYTES, reseal};

const CONTROLLER: &[u8] =
    include_bytes!("../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld");
const WINDOW: &[u8] = include_bytes!("fixtures/moving_window_count.jsonld");
const DELAY: &[u8] = include_bytes!("fixtures/frame_delay.jsonld");
/// The most a refusal may request: its message, which names an offset and at most two numbers.
const MESSAGE: u64 = 512;

/// An engine that has run frames at 0 and 1 s.
fn running(document: &[u8], mode: ExecutionMode) -> Engine {
    let mut engine = Engine::with_execution_mode(mode);
    let _ = engine.load_cxf(document).unwrap();
    let inputs: Vec<(String, Value)> = engine
        .input_definitions()
        .unwrap()
        .into_iter()
        .map(|input| {
            let value = input.min.unwrap_or_else(|| input.value_type.zero_value());
            (input.path, value)
        })
        .collect();
    let pairs: Vec<_> = inputs
        .iter()
        .map(|(path, value)| (path.as_str(), value.clone()))
        .collect();
    for time in [0.0, 1.0] {
        let frame = engine.prepare_frame(time, &pairs).unwrap();
        engine.execute_frame(frame).unwrap();
    }
    engine
}

#[test]
fn a_capture_and_its_bytes_in_kept_memory_allocate_nothing() {
    // The counter counts, so a zero below is a measurement.
    let positive = measure(|| drop(std::hint::black_box(vec![0_u8; 64])));
    assert_eq!((positive.count_total, positive.bytes_total), (1, 64));
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        // The window has the most state words and the controller the most connectors.
        let engines = [WINDOW, CONTROLLER, DELAY].map(|document| running(document, mode));
        let mut kept = engines[0].checkpoint().unwrap();
        engines[1].checkpoint_into(&mut kept).unwrap();
        let longest = engines
            .iter()
            .map(|engine| engine.state_snapshot_len().unwrap())
            .max()
            .unwrap();
        let mut buffer = vec![0; longest];
        for engine in &engines {
            let mut written = 0;
            let capture = measure(|| {
                engine.checkpoint_into(&mut kept).unwrap();
                let length = engine.state_snapshot_len().unwrap();
                written = kept.write_snapshot(&mut buffer[..length]).unwrap();
            });
            assert_eq!(capture, AllocationInfo::default(), "{mode:?}");
            assert_eq!(
                buffer[..written],
                *engine.state_snapshot().unwrap().as_bytes()
            );
            // Nor does the refusal of a short buffer.
            let refused = measure(|| {
                assert!(matches!(
                    kept.write_snapshot(&mut buffer[..written - 1]),
                    Err(EngineStateError::BufferTooSmall { .. })
                ));
            });
            assert_eq!(refused, AllocationInfo::default(), "{mode:?}");
        }
    }
}

/// `bytes` with `patch` at `at`, and a trailer that matches unless the trailer is what differs.
fn edited(bytes: &[u8], at: usize, patch: &[u8]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    bytes[at..at + patch.len()].copy_from_slice(patch);
    if at < bytes.len() - TRAILER_BYTES {
        reseal(&mut bytes);
    }
    bytes
}

/// A 115 KB snapshot, almost all of it state words, broken at its start, in its counts and at its
/// very end: whatever the walk has passed when it refuses, it has reserved nothing for it.
#[test]
fn a_refused_snapshot_allocates_only_its_message() {
    let engine = running(WINDOW, ExecutionMode::Checked);
    let bytes = engine.state_snapshot().unwrap().into_bytes();
    let end = bytes.len();
    assert!(end > 100_000, "{end}");
    // Past the period, the identity and the placement tag: the model id, then the clock.
    let model_id = 30 + 8 + 32 + 1;
    let id = u32::from_le_bytes(bytes[model_id..model_id + 4].try_into().unwrap()) as usize;
    let state_t = model_id + 4 + id;
    let value_count = state_t + 17;
    let first_value = value_count + 4;
    // The delay timer's words and the window's lie between the values and the last 28 bytes.
    let word_count = (first_value..end - 36)
        .find(|&at| {
            let field = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
            // The words, the skipped total, the flags and the trailer fill the rest.
            field.checked_mul(8) == Some((end - at - 8 - 12 - TRAILER_BYTES) as u64)
        })
        .unwrap();
    let nan = f64::NAN.to_le_bytes();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("one byte short", bytes[..end - 1].to_vec()),
        ("magic", edited(&bytes, 0, b"X")),
        ("format", edited(&bytes, 8, &[2])),
        ("version", edited(&bytes, 16, &[0xff])),
        (
            "body length",
            edited(&bytes, BODY_LENGTH_FIELD.start, &u64::MAX.to_le_bytes()),
        ),
        ("trailer", edited(&bytes, end - 1, &[bytes[end - 1] ^ 1])),
        ("period", edited(&bytes, 30, &nan)),
        ("negative period", edited(&bytes, 37, &[0x80])),
        ("placement tag", edited(&bytes, model_id - 1, &[2])),
        (
            "placement text",
            edited(&bytes, model_id - 1, &[1, 0xff, 0xff, 0xff, 0xff]),
        ),
        (
            "model id length",
            edited(&bytes, model_id, &u32::MAX.to_le_bytes()),
        ),
        ("model id text", edited(&bytes, model_id + 4, &[0xff])),
        ("time", edited(&bytes, state_t, &nan)),
        ("previous-time flag", edited(&bytes, state_t + 8, &[7])),
        ("previous time", edited(&bytes, state_t + 9, &nan)),
        (
            "value count",
            edited(&bytes, value_count, &u32::MAX.to_le_bytes()),
        ),
        ("no values", edited(&bytes, value_count, &[0; 4])),
        ("value tag", edited(&bytes, first_value, &[9])),
        (
            "word count",
            edited(&bytes, word_count, &u64::MAX.to_le_bytes()),
        ),
        (
            "word count, one off",
            edited(&bytes, word_count, &[bytes[word_count] ^ 1]),
        ),
        ("skipped total", edited(&bytes, end - 28, &nan)),
        ("flags", edited(&bytes, end - 20, &[1])),
    ];
    for (case, bytes) in cases {
        let mut refusal = None;
        let info = measure(|| refusal = EngineStateSnapshot::from_bytes(&bytes).err());
        let refusal = refusal.unwrap_or_else(|| panic!("{case}: accepted"));
        let text = match &refusal {
            EngineStateError::MalformedSnapshot { detail, .. } => detail.len(),
            _ => 0,
        };
        assert!(info.bytes_total <= MESSAGE, "{case}: {info:?} {refusal}");
        // What is still held is the message, in the capacity it grew to.
        assert!(info.bytes_current <= 2 * text as i64, "{case}: {info:?}");
        assert_eq!(text == 0, info.count_total == 0, "{case}: {info:?}");
    }
    // The bytes themselves are copied once, and nothing else is.
    let accepted = measure(|| drop(EngineStateSnapshot::from_bytes(&bytes).unwrap()));
    assert_eq!(accepted.count_total, 1, "{accepted:?}");
    assert!(accepted.bytes_total < end as u64 + 32, "{accepted:?}");
}
