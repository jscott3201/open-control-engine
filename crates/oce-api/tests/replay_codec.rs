//! Independent wire corpus and deterministic allocation-free rejection of hostile records.

use crate::expected_error::expected;
use crate::replay_oracle; // Shared helper, declared once in the binary root.

use allocation_counter::measure;
use oce_api::{
    CompatibilityDescriptor, CompatibilityMismatch, MAX_REPLAY_BYTES, ReplayError, ReplayRecord,
    Value,
};
use replay_oracle::{DESCRIPTOR, assemble, body_start, hex, offset, seal};

fn refuses<E: std::fmt::Debug>(bytes: &[u8], expected: E)
where
    ReplayError: PartialEq<E>,
{
    for _ in 0..3 {
        let census = measure(|| {
            assert_eq!(ReplayRecord::from_bytes(bytes).unwrap_err(), expected);
        });
        assert_eq!(
            census.count_total, 0,
            "admission refuses before any untrusted allocation"
        );
    }
}

#[test]
fn hand_authored_values_decode_every_domain_without_normalization() {
    let bytes = replay_oracle::values();
    for _ in 0..3 {
        let record = ReplayRecord::from_bytes(&bytes).unwrap();
        assert_eq!(record.time().to_bits(), (-0.0_f64).to_bits());
        let values = record.inputs();
        assert_eq!(
            values.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c", "d", "e", "f", "g"]
        );
        for (i, expected) in [
            Value::Real(-0.0),
            Value::Real(f64::from_bits(0x7ff8_0000_0000_0042)),
            Value::Integer(i64::MIN),
            Value::Integer(i64::MAX),
            Value::Boolean(true),
            Value::String("λ\n\0".into()),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(values[i].1.bit_eq(&expected));
        }
        assert!(matches!(values[6].1, Value::Enum { ordinal: 4, .. }));
        let events = record.diagnostics();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].block, "α");
        assert_eq!(events[0].message, "x\0\n");
        assert_eq!(events[0].code, oce_api::RuntimeWarningCode::ExtractorEmpty);
        assert_eq!(events[0].block_index, 0x1020_3040);
        assert_eq!(events[1].code, oce_api::RuntimeWarningCode::LogDomain);
        assert_eq!(events[1].block_index, u32::MAX);
        assert_eq!(events[0].t.to_bits(), (-0.0_f64).to_bits());
        assert_eq!(events[1].t.to_bits(), 0x7ff8_0000_0000_0042);
        assert_eq!(events[0].level, oce_api::AssertLevel::Warning);
        assert_eq!(record.as_bytes(), bytes);
    }
}

#[test]
fn header_version_lengths_integrity_and_every_truncation_refuse_repeatedly() {
    let bytes = replay_oracle::values();
    for len in 0..bytes.len() {
        refuses(
            &bytes[..len],
            if len < 20 {
                expected!(ReplayError::Header)
            } else {
                expected!(ReplayError::Length { offset: 12 })
            },
        );
    }
    let mut changed = bytes.clone();
    changed[0] ^= 1;
    refuses(&changed, ReplayError::Header);
    changed = bytes.clone();
    changed[8..12].copy_from_slice(&2_u32.to_le_bytes());
    refuses(
        &changed,
        expected!(ReplayError::UnsupportedFormat { revision: 2 }),
    );
    changed = bytes.clone();
    changed[12..20].fill(255);
    refuses(&changed, expected!(ReplayError::Length { offset: 12 }));
    for i in 20..bytes.len() {
        changed.clone_from(&bytes);
        changed[i] ^= 1;
        refuses(&changed, ReplayError::Integrity);
    }
    // Repair outer length/checksum on every partial body. The field parser still rejects it,
    // without a panic or an allocation; exact first cause repeats for each particular prefix.
    for end in 20..bytes.len() - 16 {
        let mut prefix = bytes[..end].to_vec();
        prefix[12..20].copy_from_slice(&((end - 20) as u64).to_le_bytes());
        prefix.extend([0; 16]);
        seal(&mut prefix);
        let error = ReplayRecord::from_bytes(&prefix).unwrap_err();
        assert!(matches!(error, ReplayError::Length { .. }));
        refuses(&prefix, error);
    }
}

#[test]
fn rechecksummed_tags_boolean_enum_utf8_time_counts_and_suffix_are_not_canonical() {
    let bytes = replay_oracle::values();
    let value = |key: u8| offset(&bytes, &[1, 0, 0, 0, key]) + 5;
    let mut cases = vec![
        (
            20,
            1,
            expected!(ReplayError::UnsupportedExactness { tag: 1 }),
        ),
        (21, 2, expected!(ReplayError::UnknownPlacement { tag: 2 })),
        (
            value(b'a'),
            9,
            expected!(ReplayError::UnknownValue { tag: 9 }),
        ),
        (
            value(b'e') + 1,
            2,
            expected!(ReplayError::Noncanonical {
                offset: value(b'e') + 1,
            }),
        ),
        (
            value(b'f') + 5,
            255,
            expected!(ReplayError::Utf8 {
                offset: value(b'f') + 5,
            }),
        ),
        (
            value(b'g') + 5,
            b'X',
            expected!(ReplayError::EnumDomain {
                offset: value(b'g') + 1,
            }),
        ),
        (
            value(b'g') + 5 + 26,
            0,
            expected!(ReplayError::EnumDomain {
                offset: value(b'g') + 1,
            }),
        ),
        (
            value(b'g') + 5 + 26,
            5,
            expected!(ReplayError::EnumDomain {
                offset: value(b'g') + 1,
            }),
        ),
        (
            offset(&bytes, b"log-domain") - 5,
            1,
            expected!(ReplayError::UnknownSeverity { tag: 1 }),
        ),
    ];
    let code = offset(&bytes, b"extractor-empty");
    for at in [code, code + "extractor-empty".len()] {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        refuses(&changed, ReplayError::Integrity);
    }
    cases.push((code, 255, expected!(ReplayError::Utf8 { offset: code })));
    cases.push((
        code - 4,
        0,
        expected!(ReplayError::UnknownWarningCode { offset: code - 4 }),
    ));
    cases.push((
        code - 1,
        255,
        expected!(ReplayError::Length { offset: code }),
    ));
    cases.push((
        code,
        b'X',
        expected!(ReplayError::UnknownWarningCode { offset: code - 4 }),
    ));
    for tag in 5..=255 {
        cases.push((
            value(b'a'),
            tag,
            expected!(ReplayError::UnknownValue { tag }),
        ));
    }
    for (at, byte, expected) in cases {
        let mut changed = bytes.clone();
        changed[at] = byte;
        seal(&mut changed);
        refuses(&changed, expected);
    }
    for bits in [
        f64::NAN.to_bits(),
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
    ] {
        let mut changed = bytes.clone();
        changed[body_start()..body_start() + 8].copy_from_slice(&bits.to_le_bytes());
        seal(&mut changed);
        refuses(&changed, ReplayError::NonFiniteTime);
    }
    for at in [22, body_start() + 8, value(b'f') + 1] {
        let mut changed = bytes.clone();
        changed[at..at + 4].fill(255);
        seal(&mut changed);
        // Strings report the start of missing bytes; count reports the count prefix.
        refuses(
            &changed,
            expected!(ReplayError::Length {
                offset: if at == body_start() + 8 { at } else { at + 4 },
            }),
        );
    }
    let mut changed = bytes.clone();
    let end = changed.len() - 16;
    changed.insert(end, 0);
    changed[12..20].copy_from_slice(&((end + 1 - 20) as u64).to_le_bytes());
    seal(&mut changed);
    refuses(
        &changed,
        expected!(ReplayError::Noncanonical { offset: end }),
    );
}

#[test]
fn duplicate_and_unordered_keys_refuse_for_both_input_and_output_sections() {
    for output in [false, true] {
        for keys in [["a", "a"], ["z", "a"], ["", "a"]] {
            let mut payload = vec![0; 8];
            if output {
                payload.extend(0_u32.to_le_bytes());
            }
            payload.extend(2_u32.to_le_bytes());
            let at = body_start() + payload.len();
            for key in keys {
                replay_oracle::string(&mut payload, key);
                payload.extend([2, 0]);
            }
            if !output {
                payload.extend(0_u32.to_le_bytes());
            }
            payload.extend(0_u32.to_le_bytes());
            let bytes = assemble(DESCRIPTOR, None, &payload);
            refuses(
                &bytes,
                expected!(ReplayError::Noncanonical {
                    offset: at + if keys[0].is_empty() { 0 } else { 7 },
                }),
            );
        }
    }
}

#[test]
fn malformed_descriptor_fields_refuse_instead_of_becoming_ignored_extensions() {
    let payload = hex(include_str!("fixtures/replay_add.hex"));
    for text in [
        DESCRIPTOR.replace("compatibility:1", "compatibility:01"),
        DESCRIPTOR.replace("catalog-schema:1", "catalog-schema:0"),
        DESCRIPTOR.replace("io-schema:1", "io-schema:4294967296"),
        DESCRIPTOR.replace("792b6a02", "792B6A02"),
        DESCRIPTOR.replace("HostTick-v1", "arbitrary"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v01"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v0"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-1"),
        DESCRIPTOR.replace("HostTick-v1", "Host-Tick-v1"),
        DESCRIPTOR.replace("HostTick-v1", "Host_Tick-v1"),
        DESCRIPTOR.replace("HostTick-v1", "1HostTick-v1"),
        DESCRIPTOR.replace("HostTick-v1", "-v1"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v4294967296"),
        // Hostile spellings of the profile label: never normalised, never read as another label.
        DESCRIPTOR.replace("HostTick-v1", "HostT\u{ed}ck-v1"),
        DESCRIPTOR.replace("HostTick-v1", "\u{41d}ostTick-v1"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v1 "),
        DESCRIPTOR.replace("HostTick-v1", " HostTick-v1"),
        DESCRIPTOR.replace("HostTick-v1", "Host\u{7}Tick-v1"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v1\t"),
        DESCRIPTOR.replace("HostTick-v1", "Host\0Tick-v1"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v1\0"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-V1"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v+1"),
        DESCRIPTOR.replace("HostTick-v1", "HostTick-v-1"),
        DESCRIPTOR.replace("0.14.0", "010.14.0"),
        DESCRIPTOR.replace("0.14.0", "0.14.0-01"),
        DESCRIPTOR.replace("0.14.0", "0.14.0+"),
        DESCRIPTOR.replace("content:none", "content:"),
        // The descriptor release 0.4.0 wrote under this same revision number (its last three
        // lines differ): the `export` line is refused by the grammar, never read as content.
        DESCRIPTOR.replace(
            "execution-profile-schema:1\noce-api-version:0.14.0\ncontent:none",
            "execution-profile-schema:2\noce-api-version:0.4.0\nexport:none",
        ),
        DESCRIPTOR.replace("content:none", "export:none"),
        DESCRIPTOR.replace(
            "content:none",
            "content:cxf:fnv1a128:00000000000000000000000000000000",
        ),
        DESCRIPTOR.replace(
            "content:none",
            &format!("content:oce:canon1:{}", "0".repeat(63)),
        ),
        DESCRIPTOR.replace(
            "content:none",
            &format!("content:oce:canon1:{}", "A".repeat(64)),
        ),
        DESCRIPTOR.replace("value-schema:1\n", ""),
        DESCRIPTOR.replace("\n", "\r\n"),
        format!("{DESCRIPTOR}extra:1\n"),
        DESCRIPTOR.trim_end().into(),
        "".into(),
        "x".repeat(1025),
    ] {
        refuses(
            &assemble(&text, None, &payload),
            ReplayError::MalformedDescriptor,
        );
    }
}

#[test]
fn every_public_fact_has_an_ordered_typed_eligibility_refusal() {
    let expected = CompatibilityDescriptor::current(None);
    let payload = hex(include_str!("fixtures/replay_add.hex"));
    for (from, to, cause) in [
        (
            "compatibility:1",
            "compatibility:3",
            CompatibilityMismatch::DescriptorRevision,
        ),
        (
            "compatibility:1",
            "compatibility:2",
            CompatibilityMismatch::DescriptorRevision,
        ),
        (
            "catalog-schema:1",
            "catalog-schema:2",
            CompatibilityMismatch::CatalogSchema,
        ),
        (
            "792b6a02",
            "092b6a02",
            CompatibilityMismatch::CatalogContent,
        ),
        (
            "io-schema:1",
            "io-schema:2",
            CompatibilityMismatch::IoSchema,
        ),
        (
            "value-schema:1",
            "value-schema:2",
            CompatibilityMismatch::ValueSchema,
        ),
        (
            "parameter-schema:1",
            "parameter-schema:2",
            CompatibilityMismatch::ParameterSchema,
        ),
        (
            "HostTick-v1",
            "HostTick-v2",
            CompatibilityMismatch::ExecutionProfile,
        ),
        // The label the event-iteration driver will carry (#1200) is well formed and names
        // another profile.
        (
            "HostTick-v1",
            "EventSettled-v1",
            CompatibilityMismatch::ExecutionProfile,
        ),
        (
            "execution-profile-schema:1",
            "execution-profile-schema:2",
            CompatibilityMismatch::ExecutionProfile,
        ),
        (
            "0.14.0",
            "0.14.0-next.1+build.01",
            CompatibilityMismatch::Build,
        ),
        (
            "content:none",
            "content:oce:canon1:0000000000000000000000000000000000000000000000000000000000000000",
            CompatibilityMismatch::ContentIdPresence,
        ),
    ] {
        // Simultaneous foreign target proves descriptor precedence over placement.
        let bytes = assemble(
            &DESCRIPTOR.replace(from, to),
            Some(("foreign", "foreign")),
            &payload,
        );
        for _ in 0..3 {
            let record = ReplayRecord::from_bytes(&bytes).unwrap();
            assert_eq!(
                record.check_compatible(&expected),
                expected!(ReplayError::DescriptorMismatch { source: cause })
            );
        }
    }
    // A present expected content id is compared exactly, never treated as a wildcard.
    let mut engine = oce_api::Engine::new();
    let _ = engine
        .load_cxf(include_bytes!("fixtures/legacy_frame_add.jsonld"))
        .unwrap();
    let descriptor = CompatibilityDescriptor::current(Some(&engine.content_id().unwrap()));
    let text = descriptor.to_string();
    let at = text.find("content:oce:canon1:").unwrap() + "content:oce:canon1:".len();
    let mut changed = text.into_bytes();
    changed[at] = if changed[at] == b'0' { b'1' } else { b'0' };
    let record = ReplayRecord::from_bytes(&assemble(
        std::str::from_utf8(&changed).unwrap(),
        None,
        &payload,
    ))
    .unwrap();
    assert_eq!(
        record.check_compatible(&descriptor),
        expected!(ReplayError::DescriptorMismatch {
            source: CompatibilityMismatch::ContentIdMismatch
        })
    );
}

#[test]
fn a_record_carrying_a_release_0_12_0_descriptor_has_the_same_profile_and_another_build() {
    // Engines up to 0.12.0 wrote the same label, `HostTick-v1`, beside their own version, so
    // such a record reads as the same profile and is refused only for its build.
    let expected = CompatibilityDescriptor::current(None);
    let payload = hex(include_str!("fixtures/replay_add.hex"));
    let current_version = format!("oce-api-version:{}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(
        DESCRIPTOR
            .matches("execution-profile:HostTick-v1\n")
            .count(),
        1
    );
    assert_eq!(DESCRIPTOR.matches(&current_version).count(), 1);
    let release = DESCRIPTOR.replace(&current_version, "oce-api-version:0.12.0\n");
    assert_ne!(release, DESCRIPTOR);
    let bytes = assemble(&release, None, &payload);
    for _ in 0..3 {
        let record = ReplayRecord::from_bytes(&bytes).unwrap();
        assert_eq!(
            record.check_compatible(&expected),
            expected!(ReplayError::DescriptorMismatch {
                source: CompatibilityMismatch::Build
            })
        );
    }
}

#[test]
fn a_well_formed_profile_label_decodes_and_compares_exactly_never_as_compatible() {
    // The grammar accepts any well-formed label so another profile reads as a profile mismatch.
    // A case variant, another revision or a longer name decodes, then never compares as equal.
    let expected = CompatibilityDescriptor::current(None);
    let payload = hex(include_str!("fixtures/replay_add.hex"));
    let mut labels = [
        "hosttick-v1",
        "HOSTTICK-v1",
        "hostTick-v1",
        "HostTick-v2",
        "HostTick-v10",
        "HostTick-v4294967295",
        "HostTick1-v1",
        "EventSettled-v1",
        "E-v1",
    ]
    .map(String::from)
    .to_vec();
    // The longest well-formed descriptor: a profile name that brings the text to the cap.
    let pad = 1024 - DESCRIPTOR.len();
    labels.push(format!("HostTick{}-v1", "a".repeat(pad)));
    for label in labels {
        let text = DESCRIPTOR.replace("HostTick-v1", &label);
        assert!(text.len() <= 1024, "{label}");
        let bytes = assemble(&text, None, &payload);
        for _ in 0..3 {
            let record = ReplayRecord::from_bytes(&bytes).unwrap();
            assert_eq!(
                record.check_compatible(&expected),
                expected!(ReplayError::DescriptorMismatch {
                    source: CompatibilityMismatch::ExecutionProfile
                }),
                "{label}"
            );
        }
    }
}

#[test]
fn a_well_formed_descriptor_one_byte_past_the_cap_is_malformed() {
    let payload = hex(include_str!("fixtures/replay_add.hex"));
    let at = DESCRIPTOR.replace(
        "HostTick-v1",
        &format!("HostTick{}-v1", "a".repeat(1024 - DESCRIPTOR.len())),
    );
    assert_eq!(at.len(), 1024);
    ReplayRecord::from_bytes(&assemble(&at, None, &payload)).unwrap();
    let past = at.replace("HostTick", "HostTicka");
    assert_eq!(past.len(), 1025);
    refuses(
        &assemble(&past, None, &payload),
        ReplayError::MalformedDescriptor,
    );
}

#[test]
fn target_labels_are_canonical_and_foreign_components_refuse_independently() {
    let payload = hex(include_str!("fixtures/replay_add.hex"));
    let expected = CompatibilityDescriptor::current(None);
    for target in [
        ("foreign", std::env::consts::OS),
        (std::env::consts::ARCH, "foreign"),
    ] {
        let bytes = assemble(DESCRIPTOR, Some(target), &payload);
        for _ in 0..3 {
            assert_eq!(
                ReplayRecord::from_bytes(&bytes)
                    .unwrap()
                    .check_compatible(&expected),
                Err(ReplayError::TargetMismatch)
            );
        }
    }
    for label in ["", "a-b", "MACOS", "☃"] {
        refuses(
            &assemble(DESCRIPTOR, Some((label, "linux")), &payload),
            expected!(ReplayError::Noncanonical { offset: 22 }),
        );
    }
}

#[test]
fn inclusive_record_cap_accepts_a_full_string_and_one_past_allocates_nothing() {
    let mut payload = vec![0; 8];
    payload.extend(0_u32.to_le_bytes()); // no inputs
    payload.extend(1_u32.to_le_bytes()); // one output
    replay_oracle::string(&mut payload, "s");
    payload.push(3);
    let overhead = assemble(DESCRIPTOR, None, &[payload.clone(), vec![0; 8]].concat()).len();
    let text_len = MAX_REPLAY_BYTES - overhead;
    payload.extend((text_len as u32).to_le_bytes());
    payload.resize(payload.len() + text_len, b'x');
    payload.extend(0_u32.to_le_bytes());
    let mut bytes = assemble(DESCRIPTOR, None, &payload);
    drop(payload);
    assert_eq!(bytes.len(), MAX_REPLAY_BYTES);
    let census = measure(|| {
        let record = ReplayRecord::from_bytes(&bytes).unwrap();
        assert!(matches!(&record.outputs()[0].1, Value::String(s) if s.len() == text_len));
        assert_eq!(record.as_bytes(), bytes);
    });
    assert_eq!(census.bytes_current, 0);
    assert!(census.bytes_total <= (3 * MAX_REPLAY_BYTES) as u64);
    bytes.push(0);
    refuses(
        &bytes,
        expected!(ReplayError::TooLarge {
            actual_bytes: MAX_REPLAY_BYTES + 1,
            limit_bytes: MAX_REPLAY_BYTES,
        }),
    );
}

#[test]
fn small_wire_entries_cannot_amplify_decode_workspace_past_the_charged_budget() {
    let count = 2 * MAX_REPLAY_BYTES / 64 + 1;
    let mut payload = vec![0; 8];
    payload.extend((count as u32).to_le_bytes());
    payload.resize(payload.len() + 6 * count, 0);
    let bytes = assemble(DESCRIPTOR, None, &payload);
    assert!(bytes.len() < MAX_REPLAY_BYTES);
    // Count is possible from raw length alone but impossible under the decoded allocation budget.
    refuses(&bytes, ReplayError::WorkspaceLimit);
    let positive = measure(|| {
        std::hint::black_box(vec![0; 1024]);
    });
    assert!(positive.count_total > 0);
}
