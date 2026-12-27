//! Adversarial tests of a snapshot's frame: its length, its header, its trailer, and the order in
//! which the decoder refuses them. `state_body_refusal_tests.rs` has the body's fields.

use oce_graph::blob::{ENGINE_VERSION, EngineVersion};

use super::state_images::{BODY, TRAILER, fnv, reseal};
use crate::state::{BlockKey, ConnectorKey, WireDir};
use crate::{Engine, EngineStateError, EngineStateSnapshot};

/// The engine-version field of the fixed header: major, minor, patch as little-endian `u16`.
const VERSION_FIELD: std::ops::Range<usize> = 16..22;
/// Offset of the body-length field, which every length refusal names.
const BODY_LENGTH: usize = 22;
/// Bytes in the fixed header; the body starts here with the declared frame period.
const HEADER: usize = BODY;

const MINIMAL_LOOP: &[u8] = include_bytes!("../../../oce-cxf/tests/fixtures/minimal_loop.jsonld");

fn snapshot_bytes() -> Vec<u8> {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(MINIMAL_LOOP).unwrap();
    super::common::advance(
        &mut engine,
        0.0,
        &[("http://example.org#MinLoop.uSet", crate::Value::Real(0.0))],
    )
    .unwrap();
    engine.state_snapshot().unwrap().into_bytes()
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
}

#[test]
fn every_truncation_boundary_is_a_typed_refusal() {
    let bytes = snapshot_bytes();
    for length in 0..bytes.len() {
        // Host-owned partial durable write / power-loss model: no filesystem durability claim.
        let error = EngineStateSnapshot::from_bytes(&bytes[..length]).unwrap_err();
        assert!(
            matches!(error, EngineStateError::MalformedSnapshot { offset, .. }
            if offset == if length < HEADER + TRAILER { 0 } else { BODY_LENGTH as u64 }),
            "length {length}: {error:?}"
        );
    }
}

#[test]
fn fixed_header_refusals_follow_the_pinned_precedence() {
    let bytes = snapshot_bytes();

    let mut bad_magic = bytes.clone();
    bad_magic[0] ^= 1;
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bad_magic),
        Err(EngineStateError::MalformedSnapshot { offset: 0, .. })
    ));

    let mut unsupported = bytes.clone();
    unsupported[8..12].copy_from_slice(&2u32.to_le_bytes());
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&unsupported),
        Err(EngineStateError::UnsupportedFormat { revision: 2 })
    ));

    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&trailing),
        Err(EngineStateError::MalformedSnapshot { offset, .. }) if offset == BODY_LENGTH as u64
    ));

    // The engine version sits between the format and the length: a wrong magic or format wins
    // over it, and it wins over a wrong length, a wrong trailer and a wrong body.
    let other = EngineVersion {
        patch: ENGINE_VERSION.patch.wrapping_add(1),
        ..ENGINE_VERSION
    };
    let mut other_version = bytes.clone();
    other_version[VERSION_FIELD.end - 2..VERSION_FIELD.end]
        .copy_from_slice(&other.patch.to_le_bytes());
    let edits: [fn(&mut Vec<u8>); 5] = [
        |_| {},
        |bytes| bytes.push(0),
        |bytes| bytes.truncate(bytes.len() - 1),
        |bytes| bytes[HEADER] ^= 1,
        |bytes| bytes[BODY_LENGTH..HEADER].fill(0xff),
    ];
    for edit in edits {
        let mut edited = other_version.clone();
        edit(&mut edited);
        assert!(matches!(
            EngineStateSnapshot::from_bytes(&edited),
            Err(EngineStateError::EngineVersionMismatch { found, expected })
                if found == other && expected == ENGINE_VERSION
        ));
    }
    let mut bad_magic = other_version.clone();
    bad_magic[7] ^= 1;
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bad_magic),
        Err(EngineStateError::MalformedSnapshot { offset: 0, .. })
    ));
    let mut unsupported = other_version;
    unsupported[8..12].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&unsupported),
        Err(EngineStateError::UnsupportedFormat { revision: 0 })
    ));
}

#[test]
fn a_header_cut_inside_the_version_field_is_too_short_or_another_version() {
    // Every prefix that ends inside the version field, alone and padded out to the shortest
    // length the decoder inspects: the first is shorter than a header and trailer, the second
    // reads a version the padding completed and refuses it as another engine's.
    let bytes = snapshot_bytes();
    for cut in VERSION_FIELD.start..VERSION_FIELD.end {
        assert!(matches!(
            EngineStateSnapshot::from_bytes(&bytes[..cut]),
            Err(EngineStateError::MalformedSnapshot { offset: 0, .. })
        ));
        let mut padded = bytes[..cut].to_vec();
        padded.resize(HEADER + TRAILER, 0xff);
        match EngineStateSnapshot::from_bytes(&padded) {
            Err(EngineStateError::EngineVersionMismatch { found, expected }) => {
                assert_eq!(expected, ENGINE_VERSION);
                assert_eq!(
                    [found.major, found.minor, found.patch],
                    [0, 2, 4].map(|at| u16::from_le_bytes([padded[16 + at], padded[17 + at]]))
                );
            }
            other => panic!("cut {cut}: {:?}", other.map(|_| ())),
        }
    }
}

/// Every bit of the bytes, turned on its own. Without a new trailer the frame refuses each one:
/// those of the header by the field they are in, every later one by the trailer.
#[test]
fn every_single_bit_change_is_a_typed_refusal() {
    let mut bytes = snapshot_bytes();
    for at in 0..bytes.len() {
        for bit in 0..8 {
            bytes[at] ^= 1 << bit;
            let refused = EngineStateSnapshot::from_bytes(&bytes).unwrap_err();
            let expected = match at {
                0..8 => matches!(
                    refused,
                    EngineStateError::MalformedSnapshot { offset: 0, .. }
                ),
                8..12 => matches!(refused, EngineStateError::UnsupportedFormat { .. }),
                16..22 => matches!(refused, EngineStateError::EngineVersionMismatch { .. }),
                22..30 => matches!(
                    refused,
                    EngineStateError::MalformedSnapshot { offset: 22, .. }
                ),
                _ => matches!(refused, EngineStateError::IntegrityMismatch { .. }),
            };
            assert!(expected, "bit {bit} of byte {at}: {refused:?}");
            bytes[at] ^= 1 << bit;
        }
    }
    EngineStateSnapshot::from_bytes(&bytes).unwrap();
}

#[test]
fn integrity_mismatch_reports_recomputed_and_carried_values() {
    let mut bytes = snapshot_bytes();
    bytes[HEADER] ^= 1;
    let expected = fnv(&bytes[..bytes.len() - 16]);
    let found = u128::from_le_bytes(bytes[bytes.len() - 16..].try_into().unwrap());
    assert!(matches!(
        EngineStateSnapshot::from_bytes(&bytes),
        Err(EngineStateError::IntegrityMismatch {
            expected: actual_expected,
            found: actual_found
        }) if actual_expected == expected && actual_found == found
    ));
}

#[test]
fn key_order_is_lexicographic_over_complete_wire_bytes() {
    let short = BlockKey::Authored("z".into());
    let long = BlockKey::Authored("aa".into());
    assert!(
        short < long,
        "wire length prefix must sort before string bytes"
    );

    let low_numeric = ConnectorKey {
        owner: short.clone(),
        direction: WireDir::Out,
        port_index: 1,
    };
    let low_wire = ConnectorKey {
        owner: short,
        direction: WireDir::Out,
        port_index: 256,
    };
    assert!(
        low_wire < low_numeric,
        "little-endian port bytes must govern canonical order"
    );
}

/// One snapshot defect, in the decoder's refusal order (issue #535 pins the same rule for the
/// compiled-schedule blob, in `tests/blob_refusal_precedence.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Defect {
    /// One byte longer than the snapshot cap.
    Oversized,
    /// One byte shorter than a header and a trailer.
    Short,
    /// A magic other than `OCESTAT\0`.
    Magic,
    /// Format revision 2.
    Format,
    /// The engine version with its patch one higher. The identity, which covers the version, is
    /// left as this build wrote it: no decoder can tell, and no check after the version is reached.
    Version,
    /// A body length one more than the bytes hold.
    BodyLength,
    /// A trailer that does not match the bytes before it.
    Trailer,
    /// A negative frame period: the first field of the body, and the first body check.
    Period,
}

const REFUSAL_ORDER: [Defect; 8] = [
    Defect::Oversized,
    Defect::Short,
    Defect::Magic,
    Defect::Format,
    Defect::Version,
    Defect::BodyLength,
    Defect::Trailer,
    Defect::Period,
];

fn other_engine_version() -> EngineVersion {
    EngineVersion {
        patch: ENGINE_VERSION.patch.wrapping_add(1),
        ..ENGINE_VERSION
    }
}

fn version_bytes(version: EngineVersion) -> Vec<u8> {
    [version.major, version.minor, version.patch]
        .iter()
        .flat_map(|part| part.to_le_bytes())
        .collect()
}

fn snapshot_cap() -> usize {
    usize::try_from(crate::state::MAX_SNAPSHOT_BYTES).unwrap()
}

/// `valid` with every defect in `defects`: the field edits, each in its own bytes, then a trailer
/// over them (broken afterwards for `Trailer`), then the size edits.
fn with_defects(valid: &[u8], defects: &[Defect]) -> Vec<u8> {
    let mut bytes = valid.to_vec();
    for defect in defects {
        match defect {
            Defect::Magic => bytes[0] ^= 1,
            Defect::Format => bytes[8..12].copy_from_slice(&2u32.to_le_bytes()),
            Defect::Version => {
                bytes[VERSION_FIELD].copy_from_slice(&version_bytes(other_engine_version()));
            }
            Defect::BodyLength => {
                let body = u64_at(&bytes, BODY_LENGTH) + 1;
                bytes[BODY_LENGTH..HEADER].copy_from_slice(&body.to_le_bytes());
            }
            Defect::Period => {
                bytes[HEADER..HEADER + 8].copy_from_slice(&(-900.0f64).to_le_bytes());
            }
            Defect::Oversized | Defect::Short | Defect::Trailer => {}
        }
    }
    reseal(&mut bytes);
    if defects.contains(&Defect::Trailer) {
        *bytes.last_mut().unwrap() ^= 0x80;
    }
    if defects.contains(&Defect::Short) {
        bytes.truncate(HEADER + TRAILER - 1);
    }
    if defects.contains(&Defect::Oversized) {
        let mut oversized = vec![0u8; snapshot_cap() + 1];
        oversized[..bytes.len()].copy_from_slice(&bytes);
        bytes = oversized;
    }
    bytes
}

/// Whether `bytes` carry `defect`, read without the codec. Not asked of an oversized input, whose
/// trailer would cost a 64 MiB hash.
///
/// On a `Short` input it cannot tell whether the `BodyLength` and `Trailer` edits were applied.
/// No input that short matches its body length, and its last sixteen bytes are not a trailer, so
/// both read as present either way. A pair of `Short` with either of them therefore shows only
/// that the short-input refusal wins. That needs nothing more, because the size is checked before
/// the body length and the trailer.
fn present(defect: Defect, bytes: &[u8]) -> bool {
    assert!(
        bytes.len() <= snapshot_cap(),
        "not inspected when oversized"
    );
    let len = bytes.len();
    match defect {
        Defect::Oversized => false,
        Defect::Short => len < HEADER + TRAILER,
        Defect::Magic => bytes[..8] != *b"OCESTAT\0",
        Defect::Format => u32_at(bytes, 8) != 1,
        Defect::Version => bytes[VERSION_FIELD] != *version_bytes(ENGINE_VERSION),
        Defect::BodyLength => {
            usize::try_from(u64_at(bytes, BODY_LENGTH)).unwrap() + HEADER + TRAILER != len
        }
        Defect::Trailer => {
            fnv(&bytes[..len - TRAILER])
                != u128::from_le_bytes(bytes[len - TRAILER..].try_into().unwrap())
        }
        Defect::Period => {
            len >= HEADER + 8 && {
                let bits = u64_at(bytes, HEADER);
                let seconds = f64::from_bits(bits);
                bits != 0 && !(seconds.is_finite() && seconds > 0.0)
            }
        }
    }
}

/// The refusal `defect` earns when it is the first defect of `bytes`, as its `Debug` text: the
/// error type has no `PartialEq`, and the text names the variant and every field.
fn refusal(defect: Defect, bytes: &[u8]) -> String {
    let len = bytes.len();
    let error = match defect {
        Defect::Oversized => EngineStateError::SnapshotTooLarge {
            actual_bytes: crate::state::MAX_SNAPSHOT_BYTES + 1,
            max_bytes: crate::state::MAX_SNAPSHOT_BYTES,
        },
        Defect::Short => EngineStateError::MalformedSnapshot {
            offset: 0,
            detail: "snapshot is shorter than the fixed header and trailer".into(),
        },
        Defect::Magic => EngineStateError::MalformedSnapshot {
            offset: 0,
            detail: "invalid state-snapshot magic".into(),
        },
        Defect::Format => EngineStateError::UnsupportedFormat { revision: 2 },
        Defect::Version => EngineStateError::EngineVersionMismatch {
            found: other_engine_version(),
            expected: ENGINE_VERSION,
        },
        Defect::BodyLength => EngineStateError::MalformedSnapshot {
            offset: BODY_LENGTH as u64,
            detail: format!("body length names {} total bytes, found {len}", len + 1),
        },
        Defect::Trailer => EngineStateError::IntegrityMismatch {
            expected: fnv(&bytes[..len - TRAILER]),
            found: u128::from_le_bytes(bytes[len - TRAILER..].try_into().unwrap()),
        },
        Defect::Period => EngineStateError::MalformedSnapshot {
            offset: HEADER as u64,
            detail: "the frame period must be greater than zero seconds".into(),
        },
    };
    format!("{error:?}")
}

fn outcome(bytes: &[u8]) -> String {
    match EngineStateSnapshot::from_bytes(bytes) {
        Ok(_) => "accepted".into(),
        Err(error) => format!("{error:?}"),
    }
}

#[test]
fn each_snapshot_defect_alone_earns_its_own_refusal() {
    let valid = snapshot_bytes();
    assert_eq!(outcome(&valid), "accepted");
    for defect in REFUSAL_ORDER {
        let bytes = with_defects(&valid, &[defect]);
        // A size defect moves the body length and the trailer with it; every other defect is the
        // only one its bytes carry.
        match defect {
            Defect::Oversized => {}
            Defect::Short => assert!(present(Defect::Short, &bytes)),
            _ => {
                for other in REFUSAL_ORDER
                    .into_iter()
                    .filter(|&o| o != Defect::Oversized)
                {
                    assert_eq!(
                        present(other, &bytes),
                        other == defect,
                        "{defect:?}: {other:?}"
                    );
                }
            }
        }
        assert_eq!(outcome(&bytes), refusal(defect, &bytes), "{defect:?}");
    }
}

#[test]
fn of_every_two_snapshot_defects_the_earlier_check_wins() {
    // Every pair, so every two adjacent checks among them. Two pairs cannot occur: an input is not
    // both larger than the cap and shorter than a header, and one shorter than a header and a
    // trailer has no whole frame period to read behind the header.
    let valid = snapshot_bytes();
    for (index, &earlier) in REFUSAL_ORDER.iter().enumerate() {
        for &later in &REFUSAL_ORDER[index + 1..] {
            if matches!(
                (earlier, later),
                (Defect::Oversized, Defect::Short) | (Defect::Short, Defect::Period)
            ) {
                continue;
            }
            let bytes = with_defects(&valid, &[earlier, later]);
            if earlier != Defect::Oversized {
                assert!(present(earlier, &bytes), "{earlier:?} with {later:?}");
                assert!(present(later, &bytes), "{later:?} with {earlier:?}");
            }
            assert_eq!(
                outcome(&bytes),
                refusal(earlier, &bytes),
                "{earlier:?} with {later:?}"
            );
        }
    }
}
