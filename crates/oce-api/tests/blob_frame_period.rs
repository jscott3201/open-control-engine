//! Section 6 of a compiled-schedule blob, the declared frame period (issue #1313): what it
//! changes in the bytes, that a decoded program keeps it, every malformed form of it, and the
//! two refusals that keep a decoded program from running with windows its blob does not describe.
//!
//! The programs are G36 catalog blobs compiled again for a period (`support/blob_declared.rs`),
//! which needs no engine. `declared_frame_period.rs` has the engine that declares one, and
//! `oce-graph`'s `blob_execution` test runs one of these blobs.

// Shared helpers, declared once for this binary in its root `facade.rs`.
use crate::blob_corpus;
use crate::blob_declared;
use crate::blob_image;
use crate::blob_models;
use crate::blob_summary_facts;
use crate::expected_error::{Expected, expected};

use blob_corpus::{FIXTURES, golden};
use blob_declared::{WINDOW, WINDOWED, blocks_for, compiled_for, period};
use blob_image::{Image, rechecksum, reseal, section_6, words_crc};
use blob_models::chain;
use blob_summary_facts::{Facts, summarise, summarise_with_refusal};
use oce_api::{FramePeriod, Value, inspect_blob};
use oce_graph::blob::{
    BlobError, BlobSource, CheckedBlobError, CheckedExecutable, EncodeFault, Executable,
    HEADER_BYTES, InstanceField, MalformedFault, decode, encode,
};

/// A fixture with no moving window.
const WINDOWLESS: &str = "generic_air_economizer_high_limits_ashrae_differential";

/// The worked example's length without a period, and section 6's: id, length and eight bytes.
const WINDOWLESS_BYTES: usize = 418;
const SECTION_6_BYTES: usize = 16;

/// Legal periods from the smallest to the largest one there is.
fn legal_periods() -> [FramePeriod; 7] {
    [
        f64::from_bits(1),
        f64::MIN_POSITIVE,
        0.1,
        10.0,
        60.0,
        1e9,
        f64::MAX,
    ]
    .map(period)
}

fn image_of(bytes: &[u8]) -> Image {
    Image::from_decoded(&decode(bytes).unwrap())
}

/// The windowless program's undeclared image, and the offset section 6 would start at.
fn windowless() -> (Image, u32) {
    let bytes = golden(WINDOWLESS);
    assert_eq!(bytes.len(), WINDOWLESS_BYTES);
    (image_of(&bytes), (WINDOWLESS_BYTES - 4) as u32)
}

/// Decode, requiring the core and facade summary readers to agree with the decoder's refusal.
#[track_caller]
fn refusal(bytes: &[u8]) -> BlobError {
    let error = decode(bytes).err().expect("a refusal");
    if let BlobError::Malformed { .. } = error {
        assert_eq!(summarise(bytes).err(), Some(error), "the summary reader");
        // A malformed blob is malformed whatever period the caller asks for.
        for requested in [None, Some(period(10.0))] {
            assert_eq!(declared_refusal(bytes, requested), Some(error));
        }
    }
    error
}

/// What both execution entries say to `requested`, required to be the same.
#[track_caller]
fn declared_refusal(bytes: &[u8], requested: Option<FramePeriod>) -> Option<BlobError> {
    let live = Executable::from_blob_declared(bytes, requested);
    let checked = CheckedExecutable::from_blob_declared(bytes, requested);
    match (live, checked) {
        (Ok(live), Ok(checked)) => {
            assert_eq!(live.declared_frame_period(), requested);
            assert_eq!(checked.declared_frame_period(), requested);
            None
        }
        (
            Err(live),
            Err(CheckedBlobError::Decode {
                source: checked, ..
            }),
        ) => {
            assert_eq!(live, checked);
            Some(live)
        }
        (live, checked) => panic!("{:?} against {:?}", live.err(), checked.err()),
    }
}

fn malformed(at: u32, fault: MalformedFault) -> Expected<BlobError> {
    expected!(BlobError::Malformed { offset: at, fault })
}

#[test]
fn a_blob_of_an_engine_without_a_period_records_none() {
    for name in FIXTURES {
        let bytes = golden(name);
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.frame_period, None, "{name}");
        assert_eq!(decoded.source().frame_period, None, "{name}");
        assert_eq!(inspect_blob(&bytes).unwrap().frame_period, None, "{name}");
        // Building the same blocks for no period is building them as before.
        assert!(compiled_for(&bytes, None) == bytes, "{name}");
        // Both entries that take a period accept it when none is asked for.
        assert_eq!(declared_refusal(&bytes, None), None, "{name}");
        let executable = Executable::from_blob(&bytes).unwrap();
        assert_eq!(executable.declared_frame_period(), None, "{name}");
    }
}

#[test]
fn a_windowless_program_gains_section_6_and_a_new_total_length_and_trailer_alone() {
    let undeclared = golden(WINDOWLESS);
    for period in legal_periods() {
        let declared = compiled_for(&undeclared, Some(period));
        assert_eq!(declared.len(), WINDOWLESS_BYTES + SECTION_6_BYTES);
        let mut expected = undeclared[..WINDOWLESS_BYTES - 4].to_vec();
        expected.extend_from_slice(&6u32.to_le_bytes());
        expected.extend_from_slice(&8u32.to_le_bytes());
        expected.extend_from_slice(&period.seconds().to_bits().to_le_bytes());
        // The total length and the trailer are the other bytes that change.
        reseal(&mut expected);
        assert!(declared == expected, "{period:?}");
        assert_eq!(declared[14..16], [0, 0], "the header flags stay zero");
        assert_eq!(decode(&declared).unwrap().frame_period, Some(period));
    }
}

#[test]
fn every_fixture_keeps_its_period_through_decode_source_and_encode() {
    for name in FIXTURES {
        let undeclared = golden(name);
        let windowed = WINDOWED.contains(name);
        for period in legal_periods() {
            let declared = compiled_for(&undeclared, Some(period));
            let decoded = decode(&declared).unwrap_or_else(|err| panic!("{name}: {err}"));
            assert_eq!(decoded.frame_period, Some(period), "{name}");
            let source = decoded.source();
            assert_eq!(source.frame_period, Some(period), "{name}");
            assert!(encode(&source).unwrap() == declared, "{name}, {period:?}");
            // The test-side writer, which shares no code with the encoder, agrees.
            assert!(
                Image::from_decoded(&decoded).to_bytes() == declared,
                "{name}"
            );
            // Undeclaring it again gives the facade's blob back.
            assert!(compiled_for(&declared, None) == undeclared, "{name}");
            let holds_a_window = decoded
                .model
                .blocks
                .iter()
                .any(|block| &*block.class_iri == WINDOW);
            assert_eq!(holds_a_window, windowed, "{name}");
        }
    }
}

/// The state words of a window of `delta` seconds, from the design note: six, and two for each
/// history slot and each of four spare ones. The slots reach over the window at half the declared
/// period, are at least 8, and are never more than an undeclared window has.
fn window_words(delta: f64, seconds: f64) -> u32 {
    let undeclared = (2.0 * delta.ceil()).clamp(2_048.0, 131_072.0);
    let declared = ((2.0 * delta / seconds).ceil() + 1.0).max(8.0);
    6 + 2 * (undeclared.min(declared) as u32 + 4)
}

#[test]
fn a_period_sizes_the_windows_and_moves_neither_the_content_id_nor_a_class_hash() {
    for name in WINDOWED {
        let undeclared = golden(name);
        let before = summarise(&undeclared).unwrap();
        let program = decode(&undeclared).unwrap();
        for period in legal_periods() {
            let declared = compiled_for(&undeclared, Some(period));
            let (after, verdict) = summarise_with_refusal(&declared).unwrap();
            assert_eq!(verdict, None, "{name}, {period:?}");
            assert_eq!(after.frame_period, Some(period.seconds().to_bits()));
            assert_eq!(after.content_id, before.content_id, "{name}");
            assert_eq!(after.classes, before.classes, "{name}");
            for (block, (was, is)) in before.instances.iter().zip(&after.instances).enumerate() {
                let block = &program.model.blocks[block];
                if &*block.class_iri != WINDOW {
                    assert_eq!(was, is, "{name}: {}", block.class_iri);
                    continue;
                }
                let delta = block
                    .params
                    .values
                    .iter()
                    .find_map(|(key, value)| (&**key == "delta").then(|| value.as_real().unwrap()))
                    .expect("the window's length");
                let words = window_words(delta, period.seconds());
                assert_eq!(is.3, words, "{name}: {delta} s at {period:?}");
                assert!(is.3 <= was.3, "a declared window is never larger");
                assert_eq!(is.4, words_crc(&vec![0; words as usize]), "{name}");
            }
            // Nothing else about the program differs.
            let rest = Facts {
                frame_period: None,
                instances: before.instances.clone(),
                ..after
            };
            assert_eq!(rest, before, "{name}");
        }
    }
}

#[test]
fn a_section_6_payload_of_another_length_than_eight_is_refused_at_its_length() {
    let (mut image, start) = windowless();
    let bits = 10.0f64.to_bits().to_le_bytes();
    for length in (0..=24).filter(|&length| length != 8) {
        image.body_tail = section_6(&bits.repeat(3)[..length]);
        let expected = malformed(start + 4, MalformedFault::SectionLength);
        assert_eq!(refusal(&image.to_bytes()), expected, "{length} bytes");
    }
    // A length the bytes do not back: past the trailer, or eight with some of the eight missing.
    for length in [9, 16, 1 << 20, u32::MAX] {
        let mut tail = section_6(&bits);
        tail[4..8].copy_from_slice(&length.to_le_bytes());
        image.body_tail = tail;
        let expected = malformed(start + 4, MalformedFault::SectionLength);
        assert_eq!(
            refusal(&image.to_bytes()),
            expected,
            "length field {length}"
        );
    }
    // The control: the same tail with the right length decodes.
    image.body_tail = section_6(&bits);
    assert_eq!(
        decode(&image.to_bytes()).unwrap().frame_period,
        Some(period(10.0))
    );
}

#[test]
fn every_kind_of_illegal_period_is_refused_at_its_bits() {
    let (mut image, start) = windowless();
    for bits in [
        0.0f64.to_bits(),
        (-0.0f64).to_bits(),
        (-10.0f64).to_bits(),
        (-f64::from_bits(1)).to_bits(),
        f64::MIN.to_bits(),
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
        f64::NAN.to_bits(),
        // Quiet and signalling NaNs of both signs, with a payload.
        0x7ff8_0000_dead_beef,
        0x7ff0_0000_0000_0001,
        0xfff0_0000_dead_beef,
        u64::MAX,
    ] {
        image.frame_period = Some(bits);
        let expected = malformed(start + 8, MalformedFault::FramePeriod);
        assert_eq!(refusal(&image.to_bytes()), expected, "{bits:#018x}");
    }
}

#[test]
fn only_one_section_6_may_follow_section_5_and_nothing_may_follow_it() {
    let (mut image, start) = windowless();
    let period = section_6(&10.0f64.to_bits().to_le_bytes());
    let other = |id: u32| {
        let mut framed = period.clone();
        framed[..4].copy_from_slice(&id.to_le_bytes());
        framed
    };
    let after = start + SECTION_6_BYTES as u32;
    // Another id than 6 right after section 5 is refused as before this section existed.
    for id in [0, 1, 5, 7, 8, 6 << 8, u32::MAX] {
        image.body_tail = other(id);
        let expected = malformed(start, MalformedFault::TrailingBytes);
        assert_eq!(refusal(&image.to_bytes()), expected, "section {id} after 5");
        image.body_tail = [period.clone(), other(id)].concat();
        let expected = malformed(after, MalformedFault::TrailingBytes);
        assert_eq!(refusal(&image.to_bytes()), expected, "section {id} after 6");
    }
    // A second section 6, with the same period or another one.
    for second in [period.clone(), section_6(&60.0f64.to_bits().to_le_bytes())] {
        image.body_tail = [period.clone(), second].concat();
        let expected = malformed(after, MalformedFault::TrailingBytes);
        assert_eq!(refusal(&image.to_bytes()), expected);
    }
    // One stray byte after it.
    image.body_tail = [period.clone(), vec![0]].concat();
    let expected = malformed(after, MalformedFault::TrailingBytes);
    assert_eq!(refusal(&image.to_bytes()), expected);
}

#[test]
fn section_6_before_another_section_is_out_of_order() {
    let (image, _) = windowless();
    let sections: Vec<Vec<u8>> = image
        .sections()
        .iter()
        .zip(1u32..)
        .map(|(payload, id)| {
            let mut framed = section_6(payload);
            framed[..4].copy_from_slice(&id.to_le_bytes());
            framed
        })
        .collect();
    let period = section_6(&10.0f64.to_bits().to_le_bytes());
    for before in 0..sections.len() {
        let mut body = sections.clone();
        body.insert(before, period.clone());
        let at = HEADER_BYTES + sections[..before].iter().map(Vec::len).sum::<usize>();
        let expected = malformed(u32::try_from(at).unwrap(), MalformedFault::SectionId);
        assert_eq!(refusal(&image.assemble(&body.concat())), expected);
    }
    // The control: the same sections with 6 last decode.
    let bytes = image.assemble(&[sections.concat(), period].concat());
    decode(&bytes).unwrap();
}

#[test]
fn every_truncation_of_section_6_is_a_typed_refusal() {
    let (mut image, start) = windowless();
    let whole = section_6(&10.0f64.to_bits().to_le_bytes());
    for kept in 1..whole.len() {
        image.body_tail = whole[..kept].to_vec();
        let expected = match kept {
            // Too short to be read as a section id.
            1..=3 => malformed(start, MalformedFault::TrailingBytes),
            4..=7 => malformed(start + 4, MalformedFault::Truncated),
            _ => malformed(start + 4, MalformedFault::SectionLength),
        };
        assert_eq!(refusal(&image.to_bytes()), expected, "{kept} bytes kept");
    }
    // Without the length and the trailer made to match, every prefix fails before the sections.
    image.body_tail = whole;
    let bytes = image.to_bytes();
    decode(&bytes).unwrap();
    for length in 0..bytes.len() {
        let error = refusal(&bytes[..length]);
        assert!(matches!(error, BlobError::Malformed { .. }), "{length}");
    }
}

/// Every one-bit change of section 6, resealed: another legal period or a typed refusal.
#[test]
fn every_flipped_bit_of_section_6_is_another_period_or_a_typed_refusal() {
    for name in [WINDOWLESS, WINDOWED[0]] {
        let bytes = compiled_for(&golden(name), Some(period(10.0)));
        let start = bytes.len() - 4 - SECTION_6_BYTES;
        let (mut accepted, mut resized) = (0, 0);
        for bit in 0..8 * SECTION_6_BYTES {
            let mut flipped = bytes.clone();
            flipped[start + bit / 8] ^= 1 << (bit % 8);
            rechecksum(&mut flipped);
            let Ok(decoded) = decode(&flipped) else {
                match refusal(&flipped) {
                    BlobError::Malformed { .. } => {}
                    BlobError::InstanceMismatch {
                        field: InstanceField::StateLen,
                        ..
                    } => resized += 1,
                    other => panic!("{name}, bit {bit}: {other:?}"),
                }
                continue;
            };
            accepted += 1;
            assert!(bit >= 64, "{name}: only a period bit can still decode");
            let recorded = f64::from_bits(10.0f64.to_bits() ^ (1 << (bit - 64)));
            assert_eq!(decoded.frame_period, Some(period(recorded)), "{name}");
            assert!(encode(&decoded.source()).unwrap() == flipped, "{name}");
        }
        // All 64 bits of the period but the sign, which makes it negative. A window refuses the
        // periods that would size it differently.
        assert_eq!(accepted + resized, 63, "{name}");
        assert_eq!(resized > 0, name != WINDOWLESS, "{name}: {resized}");
    }
}

#[test]
fn a_blob_runs_only_for_the_period_it_records() {
    let periods = [None, Some(period(10.0)), Some(period(60.0))];
    for name in [WINDOWLESS, WINDOWED[0]] {
        for recorded in periods {
            let bytes = compiled_for(&golden(name), recorded);
            let plain = Executable::from_blob(&bytes).unwrap();
            assert_eq!(plain.declared_frame_period(), recorded, "{name}");
            let plain = CheckedExecutable::from_blob(&bytes).unwrap();
            assert_eq!(plain.declared_frame_period(), recorded, "{name}");
            for requested in periods {
                let refused = declared_refusal(&bytes, requested);
                if recorded == requested {
                    assert_eq!(refused, None, "{name}");
                } else {
                    let mismatch = expected!(BlobError::FramePeriodMismatch {
                        recorded,
                        requested,
                    });
                    assert_eq!(refused, mismatch, "{name}");
                }
            }
        }
    }
    // One unit in the last place apart is another period.
    let bytes = compiled_for(&golden(WINDOWLESS), Some(period(10.0)));
    let requested = Some(period(10.0f64.next_up()));
    assert_eq!(
        declared_refusal(&bytes, requested),
        expected!(BlobError::FramePeriodMismatch {
            recorded: Some(period(10.0)),
            requested,
        })
    );
}

#[test]
fn a_mismatch_is_reported_after_every_malformed_fault_and_before_any_block_is_built() {
    let declared = Some(10.0f64.to_bits());
    let requested = Some(period(60.0));
    let mismatch = expected!(BlobError::FramePeriodMismatch {
        recorded: Some(period(10.0)),
        requested,
    });

    // The last thing the structural pass reads: a stray byte in the I/O section.
    let mut image = chain();
    image.frame_period = declared;
    image.section_tail[4] = vec![0];
    assert!(matches!(
        declared_refusal(&image.to_bytes(), requested),
        Some(BlobError::Malformed {
            fault: MalformedFault::TrailingBytes,
            ..
        })
    ));

    // Everything the building pass checks comes after: its first check, a class's hash, one of a
    // built block, and its last one, a block's initial state.
    let mut hash = chain();
    hash.classes[0].1 ^= 1;
    let mut length = chain();
    length.instances[0].state_len = 1;
    let mut state = blob_models::delay();
    state.instances[1].state_crc ^= 1;
    for (mut image, late) in [
        (hash, "class hash"),
        (length, "state length"),
        (state, "initial state"),
    ] {
        image.frame_period = declared;
        let bytes = image.to_bytes();
        let own = decode(&bytes).err().expect("a refusal");
        assert!(
            !matches!(own, BlobError::Malformed { .. }),
            "{late}: {own:?}"
        );
        assert_eq!(declared_refusal(&bytes, requested), mismatch, "{late}");
        // Asked for the recorded period, the blob is refused for its own fault.
        assert_eq!(
            declared_refusal(&bytes, Some(period(10.0))),
            Some(own),
            "{late}"
        );
    }
}

#[test]
fn a_blob_whose_windows_are_not_the_recorded_period_s_is_refused() {
    let undeclared = golden(WINDOWED[0]);
    let ten = compiled_for(&undeclared, Some(period(10.0)));
    let window = decode(&ten)
        .unwrap()
        .model
        .blocks
        .iter()
        .position(|block| &*block.class_iri == WINDOW)
        .unwrap();
    let wrong_window = expected!(BlobError::InstanceMismatch {
        block: u32::try_from(window).unwrap(),
        field: InstanceField::StateLen,
    });

    // The period rewritten to another one, the trailer made to match.
    let mut other = ten.clone();
    let at = other.len() - 12;
    other[at..at + 8].copy_from_slice(&60.0f64.to_bits().to_le_bytes());
    rechecksum(&mut other);
    assert_eq!(refusal(&other), wrong_window);

    // Section 6 cut off, and added to a blob compiled for none.
    let mut image = image_of(&ten);
    image.frame_period = None;
    assert_eq!(refusal(&image.to_bytes()), wrong_window);
    let mut image = image_of(&undeclared);
    image.frame_period = Some(10.0f64.to_bits());
    assert_eq!(refusal(&image.to_bytes()), wrong_window);
}

#[test]
fn the_encoder_refuses_a_block_whose_state_length_is_not_the_recorded_period_s() {
    let bytes = golden(WINDOWED[0]);
    let decoded = decode(&bytes).unwrap();
    let window = decoded
        .model
        .blocks
        .iter()
        .position(|block| &*block.class_iri == WINDOW)
        .unwrap();
    let encoded = |built: Option<FramePeriod>, recorded: Option<FramePeriod>| {
        encode(&BlobSource {
            blocks: &blocks_for(&decoded, built),
            frame_period: recorded,
            ..decoded.source()
        })
    };
    let wrong_length = || {
        expected!(BlobError::Unencodable {
            fault: EncodeFault::StateLengthMismatch,
            index: u32::try_from(window).unwrap(),
        })
    };
    let periods = [None, Some(period(10.0)), Some(period(60.0))];
    for built in periods {
        for recorded in periods {
            let refused = encoded(built, recorded).err();
            let when = format!("built for {built:?}, {recorded:?} recorded");
            if built == recorded {
                assert_eq!(refused, None, "{when}");
            } else {
                assert_eq!(refused, wrong_length(), "{when}");
            }
        }
    }

    // 300 s at 10 s and at 10.1 s are both 61 slots, so the two are the same blocks: the source's
    // period is recorded, and the blob is the one compiled for it.
    let near = Some(period(10.1));
    assert!(encoded(Some(period(10.0)), near).unwrap() == compiled_for(&bytes, near));

    // The same check refuses a block whose parameters give another length than the model's do.
    let with_window_of = |delta: f64, declared: Option<FramePeriod>| {
        let mut other = blocks_for(&decoded, declared);
        let mut params = decoded.model.blocks[window].params.clone();
        for (name, value) in &mut params.values {
            if &**name == "delta" {
                *value = Value::Real(delta);
            }
        }
        other[window] = oce_blocks::lookup(WINDOW).unwrap().build(&params, declared);
        encode(&BlobSource {
            blocks: &other,
            frame_period: declared,
            ..decoded.source()
        })
    };
    assert_eq!(with_window_of(5_000.0, None).err(), wrong_length());
    // The length is all it compares. A window of 299 s at 10 s also has 61 slots, so that block
    // passes for the model's 300 s, and the blob has the model's parameters.
    let ten = Some(period(10.0));
    assert!(with_window_of(299.0, ten).unwrap() == compiled_for(&bytes, ten));
}

/// The content id does not cover the period, so a host that caches blobs adds the recorded period,
/// or that there is none, to its key.
#[test]
fn a_cache_keyed_by_content_id_and_period_keeps_the_blobs_of_one_program_apart() {
    let mut cache = std::collections::HashMap::new();
    let mut ids = std::collections::HashSet::new();
    let periods = [None, Some(period(10.0)), Some(period(60.0))];
    for name in [WINDOWLESS, WINDOWED[0]] {
        for recorded in periods {
            let blob = compiled_for(&golden(name), recorded);
            let summary = inspect_blob(&blob).unwrap();
            ids.insert(summary.content_id.clone());
            let key = (summary.content_id, summary.frame_period);
            assert!(cache.insert(key, blob).is_none(), "{name}, {recorded:?}");
        }
    }
    assert_eq!((ids.len(), cache.len()), (2, 6));
    let id = inspect_blob(&golden(WINDOWLESS)).unwrap().content_id;
    assert!(cache[&(id, periods[1])] == compiled_for(&golden(WINDOWLESS), periods[1]));
}

#[test]
fn a_refusal_names_both_periods_in_seconds() {
    let text = |recorded, requested| {
        let bytes = compiled_for(&golden(WINDOWLESS), recorded);
        declared_refusal(&bytes, requested).unwrap().to_string()
    };
    assert_eq!(
        text(Some(period(60.0)), None),
        "the blob's frame period is 60.0 s; the requested one is not declared"
    );
    assert_eq!(
        text(None, Some(period(0.1))),
        "the blob's frame period is not declared; the requested one is 0.1 s"
    );
    assert_eq!(
        text(Some(period(f64::MAX)), Some(period(f64::from_bits(1)))),
        "the blob's frame period is 1.7976931348623157e308 s; the requested one is 5e-324 s"
    );
    // The two periods add nothing to the size of the error the whole decoder returns.
    assert_eq!(size_of::<Option<FramePeriod>>(), 8);
    assert_eq!(size_of::<BlobError>(), 24);
}
