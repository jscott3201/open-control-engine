//! Every bound of a snapshot's body, broken alone under a trailer that matches, so the walk and
//! not the checksum refuses it. The offsets are computed from the documented layout.

use super::state_images::{BODY, IDENTITY, PLACEMENT, SnapshotImage, TRAILER, reseal};
use super::state_portability_tests::target_bound_model;
use crate::{Engine, EngineStateError, EngineStateSnapshot, StatePortability};

const CONTROLLER: &[u8] =
    include_bytes!("../../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld");
const MINIMAL_LOOP: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");

fn captured(document: &[u8], frame: bool) -> SnapshotImage {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(document).unwrap();
    if frame {
        super::common::advance_synthetic(&mut engine, 1.5).unwrap();
    }
    SnapshotImage::of(&engine.state_snapshot().unwrap())
}

/// Where each field behind the placement of a portable snapshot lies.
struct Fields {
    model_id: usize,
    state_t: usize,
    prev_flag: usize,
    prev_t: usize,
    value_count: usize,
    first_value: usize,
    word_count: usize,
    skipped: usize,
    flags: usize,
}

fn fields(image: &SnapshotImage) -> Fields {
    assert_eq!(image.placement, StatePortability::Portable);
    let model_id = PLACEMENT + 1;
    let state_t = model_id + 4 + image.model_id.len();
    let value_count = state_t + 8 + 1 + 8;
    let flags = image.encode().len() - TRAILER - 4;
    Fields {
        model_id,
        state_t,
        prev_flag: state_t + 8,
        prev_t: state_t + 9,
        value_count,
        first_value: value_count + 4,
        word_count: flags - 8 - 8 * image.words.len() - 8,
        skipped: flags - 8,
        flags,
    }
}

/// The refusal of `bytes` with `patch` at `at` and a new trailer: where, and why.
fn refusal(bytes: &[u8], at: usize, patch: &[u8]) -> (usize, String) {
    let mut edited = bytes.to_vec();
    edited[at..at + patch.len()].copy_from_slice(patch);
    assert_ne!(edited, bytes, "an edit at {at}");
    reseal(&mut edited);
    refused(&edited)
}

fn refused(bytes: &[u8]) -> (usize, String) {
    match EngineStateSnapshot::from_bytes(bytes) {
        Err(EngineStateError::MalformedSnapshot { offset, detail }) => (offset as usize, detail),
        other => panic!("expected MalformedSnapshot, got {:?}", other.map(drop)),
    }
}

#[test]
fn every_bound_of_a_portable_body_refuses_at_its_own_offset() {
    let image = captured(MINIMAL_LOOP, true);
    let bytes = image.encode();
    let at = fields(&image);
    EngineStateSnapshot::from_bytes(&bytes).unwrap();
    assert_eq!(bytes[at.first_value], 0, "the first value is a Real");

    for tag in 2..=u8::MAX {
        assert_eq!(
            refusal(&bytes, PLACEMENT, &[tag]),
            (PLACEMENT, format!("invalid placement tag {tag}"))
        );
    }

    // Lengths are compared with their bound before a byte of the text is read, and one within the
    // bound with what is left.
    for length in [257, u32::MAX] {
        assert_eq!(
            refusal(&bytes, at.model_id, &length.to_le_bytes()),
            (
                at.model_id,
                format!("model id is {length} bytes long, outside 0 to 256")
            )
        );
    }
    assert_eq!(
        refusal(&bytes, at.model_id + 4, &[0xff]),
        (at.model_id + 4, "string is not valid UTF-8".into())
    );

    for time in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            refusal(&bytes, at.state_t, &time.to_le_bytes()),
            (at.state_t, "model time is not finite".into())
        );
    }
    for flag in 2..=u8::MAX {
        assert_eq!(
            refusal(&bytes, at.prev_flag, &[flag]),
            (at.prev_flag, format!("invalid previous-time flag {flag}"))
        );
    }
    // Present, and any other bits than those of the model time.
    for time in [1.500_000_000_000_000_2, f64::NAN, 0.0] {
        assert_eq!(
            refusal(&bytes, at.prev_t, &time.to_le_bytes()),
            (
                at.prev_t,
                "previous tick time must be finite and bit-equal to model time".into()
            )
        );
    }
    // Absent, and any bits at all.
    assert_eq!(
        refusal(&bytes, at.prev_flag, &[0]),
        (at.prev_t, "an absent previous tick time is not zero".into())
    );

    for tag in (0..=u8::MAX).filter(|tag| ![0, 1, 2, 4].contains(tag)) {
        assert_eq!(
            refusal(&bytes, at.first_value, &[tag]),
            (at.first_value, format!("invalid value tag {tag}"))
        );
    }
    for total in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            refusal(&bytes, at.skipped, &total.to_le_bytes()),
            (at.skipped, "skipped total is not finite".into())
        );
    }
    for bit in 0..32 {
        let flags = 1u32 << bit;
        assert_eq!(
            refusal(&bytes, at.flags, &flags.to_le_bytes()),
            (at.flags, format!("reserved flags are nonzero: {flags:#x}"))
        );
    }
}

#[test]
fn every_illegal_frame_period_refuses_at_its_bits_and_every_legal_one_is_read_back() {
    let bytes = captured(MINIMAL_LOOP, true).encode();
    // No period: eight zero bytes.
    assert_eq!(bytes[BODY..BODY + 8], [0; 8]);
    let decoded = EngineStateSnapshot::from_bytes(&bytes).unwrap();
    assert_eq!(decoded.parts.frame_period, None);

    let not_positive = "the frame period must be greater than zero seconds";
    let not_finite = "the frame period must be a finite number of seconds";
    for (bits, why) in [
        // Not the zero that means "not declared".
        ((-0.0f64).to_bits(), not_positive),
        ((-900.0f64).to_bits(), not_positive),
        ((-f64::from_bits(1)).to_bits(), not_positive),
        (f64::MIN.to_bits(), not_positive),
        (f64::INFINITY.to_bits(), not_finite),
        (f64::NEG_INFINITY.to_bits(), not_finite),
        // Quiet and signalling NaNs of both signs, with a payload.
        (f64::NAN.to_bits(), not_finite),
        (0x7ff8_0000_dead_beef, not_finite),
        (0x7ff0_0000_0000_0001, not_finite),
        (0xfff0_0000_dead_beef, not_finite),
        (u64::MAX, not_finite),
    ] {
        assert_eq!(
            refusal(&bytes, BODY, &bits.to_le_bytes()),
            (BODY, why.into()),
            "{bits:#018x}"
        );
    }

    for seconds in [
        f64::from_bits(1),
        f64::MIN_POSITIVE,
        0.1,
        60.0,
        900.0,
        1e9,
        f64::MAX,
    ] {
        let mut declared = bytes.clone();
        declared[BODY..BODY + 8].copy_from_slice(&seconds.to_le_bytes());
        reseal(&mut declared);
        let decoded = EngineStateSnapshot::from_bytes(&declared).unwrap();
        let period = decoded.parts.frame_period.expect("a period");
        assert_eq!(period.seconds().to_bits(), seconds.to_bits());
        assert_eq!(SnapshotImage::of(&decoded).encode(), declared);
    }
}

#[test]
fn a_value_payload_out_of_its_range_refuses_and_a_defined_one_decodes() {
    use crate::state_codec::SnapshotValue::{Boolean, Enum, Integer, Real};
    let mut image = captured(MINIMAL_LOOP, true);
    image.values = vec![
        Boolean(true),
        Enum(1),
        Enum(u32::MAX),
        Integer(i64::MIN),
        Real(u64::MAX),
    ];
    let bytes = image.encode();
    let first = fields(&image).first_value;
    // What the bytes alone allow, a decoder without a program takes.
    let decoded = EngineStateSnapshot::from_bytes(&bytes).unwrap();
    assert_eq!(SnapshotImage::of(&decoded).values, image.values);
    for value in 2..=u8::MAX {
        assert_eq!(
            refusal(&bytes, first + 1, &[value]),
            (first + 1, format!("invalid Boolean value {value}"))
        );
    }
    assert_eq!(
        refusal(&bytes, first + 3, &0u32.to_le_bytes()),
        (first + 3, "connector enum ordinal is zero".into())
    );
}

#[test]
fn hostile_counts_refuse_before_the_first_entry_is_read() {
    for document in [MINIMAL_LOOP, CONTROLLER] {
        let image = captured(document, true);
        let bytes = image.encode();
        let at = fields(&image);
        let behind = bytes.len() - TRAILER - at.first_value;
        // The shortest value takes two bytes, so more than half of what is left cannot be there.
        for count in [behind as u32 / 2 + 1, u32::MAX] {
            let (offset, detail) = refusal(&bytes, at.value_count, &count.to_le_bytes());
            assert_eq!(offset, at.first_value, "{detail}");
            assert!(detail.contains("connector value count"), "{detail}");
        }
        // A count that fits, one more or fewer than the values, runs into the words.
        let values = image.values.len() as u32;
        for count in [values - 1, values + 1, 0] {
            refusal(&bytes, at.value_count, &count.to_le_bytes());
        }
        // The words and what follows them fill the rest, so only one count is right. The largest
        // ones overflow a product and a sum.
        let words = image.words.len() as u64;
        for count in [0, words - 1, words + 1, u64::MAX, u64::MAX / 8, 1 << 61] {
            assert_eq!(
                refusal(&bytes, at.word_count, &count.to_le_bytes()),
                (
                    at.word_count,
                    format!("state word count {count} does not fill the rest of the body")
                )
            );
        }
    }
}

#[test]
fn placement_texts_refuse_outside_their_bounds_and_inside_a_character() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(target_bound_model(), Some("urn:test:sun-model"))
        .unwrap();
    let image = SnapshotImage::of(&engine.state_snapshot().unwrap());
    let StatePortability::TargetBound { arch, .. } = &image.placement else {
        panic!("SunRiseSet is target-bound")
    };
    let bytes = image.encode();
    let arch_length = PLACEMENT + 1;
    let os_length = arch_length + 4 + arch.len();
    for (at, what) in [
        (arch_length, "placement architecture"),
        (os_length, "placement operating system"),
    ] {
        for length in [0, 33, u32::MAX] {
            assert_eq!(
                refusal(&bytes, at, &length.to_le_bytes()),
                (
                    at,
                    format!("{what} is {length} bytes long, outside 1 to 32")
                )
            );
        }
        assert_eq!(
            refusal(&bytes, at + 4, &[0xc3, 0x28]),
            (at + 4, "string is not valid UTF-8".into())
        );
    }
    // A portable snapshot whose tag claims a target reads the next bytes as an architecture.
    let portable = captured(MINIMAL_LOOP, false);
    let bytes = portable.encode();
    assert!(portable.model_id.len() <= 32);
    refusal(&bytes, PLACEMENT, &[1]);
}

/// A body cut anywhere, under a header and a trailer that match the shorter length: each field
/// checks what is left before it reads.
#[test]
fn every_shorter_body_with_a_matching_frame_refuses() {
    for (document, frame) in [(MINIMAL_LOOP, true), (MINIMAL_LOOP, false)] {
        let bytes = captured(document, frame).encode();
        let body = &bytes[BODY..bytes.len() - TRAILER];
        for length in 0..body.len() {
            let cut = super::state_images::framed(b"OCESTAT\0", 1, &body[..length]);
            let (offset, detail) = refused(&cut);
            assert!(
                (BODY..=BODY + length).contains(&offset),
                "{length}: {offset}: {detail}"
            );
        }
        for extra in 1..=16 {
            let mut longer = body.to_vec();
            longer.resize(body.len() + extra, 0);
            refused(&super::state_images::framed(b"OCESTAT\0", 1, &longer));
        }
    }
}

/// Every single byte of the body set to values that turn on edges, under a matching trailer. The
/// decoder may take the bytes (a value's payload, a digest) or refuse them. It never panics, and
/// what it takes encodes to the same bytes again.
#[test]
fn an_edited_byte_with_a_matching_trailer_decodes_to_itself_or_refuses() {
    let bytes = captured(CONTROLLER, true).encode();
    let mut taken = 0;
    for at in BODY..bytes.len() - TRAILER {
        for value in [0, 1, 0x7f, 0x80, 0xff, bytes[at] ^ 1] {
            let mut edited = bytes.clone();
            edited[at] = value;
            reseal(&mut edited);
            match EngineStateSnapshot::from_bytes(&edited) {
                Ok(snapshot) => {
                    assert_eq!(SnapshotImage::of(&snapshot).encode(), edited, "{at}");
                    taken += 1;
                }
                Err(EngineStateError::MalformedSnapshot { offset, .. }) => {
                    assert!((BODY..edited.len()).contains(&(offset as usize)), "{at}");
                }
                Err(other) => panic!("{at}: {other:?}"),
            }
        }
    }
    assert!(
        taken > 32 * 5,
        "the identity alone takes any bytes: {taken}"
    );
    assert_eq!(IDENTITY + 32, PLACEMENT);
}
