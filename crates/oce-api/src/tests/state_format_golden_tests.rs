//! Independent byte and identity vectors for the current wire formats: a snapshot and a program
//! manifest that hold every kind of value, key and optional field. No numerical oracle applies to
//! these codecs.
//!
//! The header's engine-version field and the identity's version bytes are derived here from
//! this crate's version string, not from the codec's constant, so the pinned checksums below move
//! with every workspace version bump (see `.agents/project-facts.md`).

use std::sync::Arc;

use oce_blocks::BlockKind;
use oce_model::resolved_model::DomainKey;
use oce_model::{EnumClassId, Value, ValueType};
use sha2::{Digest, Sha256};

use super::state_images::{SnapshotImage, export_of, exported, fnv, reseal};
use crate::program_identity::ProgramIdentity;
use crate::state::{
    BlockKey, BlockManifestEntry, ConnectorKey, ConnectorManifestEntry, EnumManifestEntry,
    ExecutionManifest, Portability, WireDir, WireValue, WireValueType,
};
use crate::state_codec::SnapshotValue;
use crate::state_program::ProgramRecord;
use crate::{
    Engine, EngineCheckpoint, EngineStateError, EngineStateSnapshot, OcError, ProgramManifest,
};

struct ExpectedWriter(Vec<u8>);

impl ExpectedWriter {
    fn byte(&mut self, value: u8) {
        self.0.push(value);
    }

    fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn string(&mut self, value: &str) {
        self.u32(value.len() as u32);
        self.0.extend_from_slice(value.as_bytes());
    }

    fn optional_text(&mut self, value: Option<&str>) {
        self.byte(u8::from(value.is_some()));
        if let Some(value) = value {
            self.string(value);
        }
    }

    fn block_key(&mut self, key: &BlockKey) {
        match key {
            BlockKey::Authored(value) => {
                self.byte(0);
                self.string(value);
            }
            BlockKey::PassThrough {
                input_path,
                output_path,
            } => {
                self.byte(1);
                self.string(input_path);
                self.string(output_path);
            }
        }
    }

    fn connector_key(&mut self, key: &ConnectorKey) {
        self.block_key(&key.owner);
        self.byte(match key.direction {
            WireDir::In => 0,
            WireDir::Out => 1,
        });
        self.u32(key.port_index);
    }

    fn value_type(&mut self, value: &WireValueType) {
        match value {
            WireValueType::Real => self.byte(0),
            WireValueType::Integer => self.byte(1),
            WireValueType::Boolean => self.byte(2),
            WireValueType::String => self.byte(3),
            WireValueType::Enum(class_path) => {
                self.byte(4);
                self.string(class_path);
            }
        }
    }

    fn value(&mut self, value: &WireValue) {
        match value {
            WireValue::Real(bits) => {
                self.byte(0);
                self.u64(*bits);
            }
            WireValue::Integer(value) => {
                self.byte(1);
                self.0.extend_from_slice(&value.to_le_bytes());
            }
            WireValue::Boolean(value) => {
                self.byte(2);
                self.byte(u8::from(*value));
            }
            WireValue::String(value) => {
                self.byte(3);
                self.string(value);
            }
            WireValue::Enum {
                class_path,
                ordinal,
            } => {
                self.byte(4);
                self.string(class_path);
                self.u32(*ordinal);
            }
        }
    }
}

const MODEL_ID: &str = "urn:test:model:Δ";

fn key(direction: WireDir, port_index: u32) -> ConnectorKey {
    ConnectorKey {
        owner: BlockKey::Authored("urn:test:block".into()),
        direction,
        port_index,
    }
}

fn vector_manifest() -> ExecutionManifest {
    let block_key = BlockKey::Authored("urn:test:block".into());
    let pass_through_key = BlockKey::PassThrough {
        input_path: "urn:test:pass:input".into(),
        output_path: "urn:test:pass:output".into(),
    };
    let input = key(WireDir::In, 0);
    let outputs = (0..4)
        .map(|index| key(WireDir::Out, index))
        .collect::<Vec<_>>();
    let enum_path = "CDL.Types.SimpleController".to_owned();
    let mut connectors = vec![ConnectorManifestEntry {
        key: input.clone(),
        path: "urn:test:input".into(),
        declaration_order: 9,
        value_type: WireValueType::Real,
        unit: Some("K".into()),
        quantity: Some("ThermodynamicTemperature".into()),
    }];
    for (index, value_type) in [
        WireValueType::Real,
        WireValueType::Integer,
        WireValueType::Boolean,
        WireValueType::Enum(enum_path.clone()),
    ]
    .into_iter()
    .enumerate()
    {
        connectors.push(ConnectorManifestEntry {
            key: outputs[index].clone(),
            path: format!("urn:test:output:{index}").into(),
            declaration_order: index as u32,
            value_type,
            unit: None,
            quantity: None,
        });
    }
    let mut driver_of = vec![(input.clone(), outputs[0].clone())];
    driver_of.extend(outputs.iter().cloned().map(|key| (key.clone(), key)));
    driver_of.sort();
    ExecutionManifest {
        portability: Portability::TargetBound {
            arch: std::env::consts::ARCH.into(),
            os: std::env::consts::OS.into(),
        },
        enums: vec![EnumManifestEntry {
            class_path: enum_path.clone(),
            members: vec!["P".into(), "PI".into(), "PD".into(), "PID".into()],
        }],
        blocks: vec![
            BlockManifestEntry {
                key: block_key.clone(),
                class_path: "CDL.Reals.Sin".into(),
                kind: BlockKind::Stateful,
                state_revision: 1,
                state_len: 1,
                params: vec![
                    ("bool".into(), WireValue::Boolean(false)),
                    (
                        "enum".into(),
                        WireValue::Enum {
                            class_path: enum_path,
                            ordinal: 1,
                        },
                    ),
                    ("int".into(), WireValue::Integer(i64::MAX)),
                    ("real".into(), WireValue::Real(f64::INFINITY.to_bits())),
                    ("string".into(), WireValue::String("λ".into())),
                ],
                inputs: vec![input.clone()],
                outputs: outputs.clone(),
            },
            BlockManifestEntry {
                key: pass_through_key.clone(),
                class_path: "urn:oce:lowering#PassThrough.Real".into(),
                kind: BlockKind::Algebraic,
                state_revision: 0,
                state_len: 0,
                params: Vec::new(),
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
        ],
        connectors: connectors.clone(),
        connections: vec![(outputs[0].clone(), input.clone())],
        schedule: vec![block_key.clone(), pass_through_key],
        connector_order: connectors.iter().map(|entry| entry.key.clone()).collect(),
        driver_of,
        state_slots: vec![(block_key, 0, 1)],
        external_inputs: vec![input],
        boundary_outputs: vec![("urn:test:boundary".into(), outputs[0].clone())],
        input_definitions: vec![crate::state_io::InputManifestEntry {
            path: "urn:test:input".into(),
            value_type: WireValueType::Real,
            min: Some(WireValue::Real((-0.0f64).to_bits())),
            max: None,
        }],
    }
}

/// The values, words and times of the vector's state, the values in the manifest's order.
fn vector_snapshot(manifest: &ExecutionManifest) -> SnapshotImage {
    let mut image = SnapshotImage {
        execution_revision: 1,
        period: 0,
        identity: [0; 32],
        placement: manifest.portability.clone(),
        model_id: MODEL_ID.into(),
        state_t: 3.5f64.to_bits(),
        prev_flag: 1,
        prev_t: 3.5f64.to_bits(),
        values: vec![
            SnapshotValue::Real(0x7ff8_0000_0000_0042),
            SnapshotValue::Real((-0.0f64).to_bits()),
            SnapshotValue::Integer(i64::MIN),
            SnapshotValue::Boolean(true),
            SnapshotValue::Enum(2),
        ],
        words: vec![0x0123_4567_89ab_cdef],
        // Finite, so the codec carries it; a restore refuses every total but `+0.0`.
        skipped: 0.75f64.to_bits(),
        flags: 0,
    };
    image.identity = expected_identity(&expected_manifest(manifest));
    image
}

/// The checkpoint that encodes to [`vector_snapshot`]. Its values are in a dense order that is
/// neither the manifest's nor its reverse.
fn vector_checkpoint(manifest: &ExecutionManifest) -> EngineCheckpoint {
    let identity = expected_identity(&expected_manifest(manifest));
    let program = ProgramRecord::forged(
        ProgramIdentity::from_digest(identity),
        manifest.portability.clone(),
        DomainKey::new(MODEL_ID),
        vec![
            (3, ValueType::Real),
            (0, ValueType::Real),
            (4, ValueType::Integer),
            (1, ValueType::Boolean),
            (2, ValueType::Enum(EnumClassId::SIMPLE_CONTROLLER)),
        ],
        1,
    );
    EngineCheckpoint {
        program: Arc::new(program),
        values: vec![
            Value::Real(-0.0),
            Value::Boolean(true),
            Value::Enum {
                class: EnumClassId::SIMPLE_CONTROLLER,
                ordinal: 2,
            },
            Value::Real(f64::from_bits(0x7ff8_0000_0000_0042)),
            Value::Integer(i64::MIN),
        ],
        words: vec![0x0123_4567_89ab_cdef],
        state_t: 3.5,
        prev_t: Some(3.5),
        skipped: 0.75,
    }
}

fn expected_manifest(manifest: &ExecutionManifest) -> Vec<u8> {
    let mut out = ExpectedWriter(Vec::new());
    match &manifest.portability {
        Portability::Portable => out.byte(0),
        Portability::TargetBound { arch, os } => {
            out.byte(1);
            out.string(arch);
            out.string(os);
        }
    }
    out.u32(manifest.enums.len() as u32);
    for entry in &manifest.enums {
        out.string(&entry.class_path);
        out.u32(entry.members.len() as u32);
        for member in &entry.members {
            out.string(member);
        }
    }
    out.u32(manifest.blocks.len() as u32);
    for block in &manifest.blocks {
        out.block_key(&block.key);
        out.string(&block.class_path);
        out.byte(match block.kind {
            BlockKind::Algebraic => 0,
            BlockKind::Stateful => 1,
        });
        out.u32(block.state_revision);
        out.u64(block.state_len);
        out.u32(block.params.len() as u32);
        for (name, value) in &block.params {
            out.string(name);
            out.value(value);
        }
        out.u32(block.inputs.len() as u32);
        for key in &block.inputs {
            out.connector_key(key);
        }
        out.u32(block.outputs.len() as u32);
        for key in &block.outputs {
            out.connector_key(key);
        }
    }
    out.u32(manifest.connectors.len() as u32);
    for connector in &manifest.connectors {
        out.connector_key(&connector.key);
        out.string(&connector.path);
        out.u32(connector.declaration_order);
        out.value_type(&connector.value_type);
        out.optional_text(connector.unit.as_deref());
        out.optional_text(connector.quantity.as_deref());
    }
    out.u32(manifest.connections.len() as u32);
    for (from, to) in &manifest.connections {
        out.connector_key(from);
        out.connector_key(to);
    }
    out.u32(manifest.schedule.len() as u32);
    for key in &manifest.schedule {
        out.block_key(key);
    }
    out.u32(manifest.connector_order.len() as u32);
    for key in &manifest.connector_order {
        out.connector_key(key);
    }
    out.u32(manifest.driver_of.len() as u32);
    for (key, driver) in &manifest.driver_of {
        out.connector_key(key);
        out.connector_key(driver);
    }
    out.u32(manifest.state_slots.len() as u32);
    for (key, offset, length) in &manifest.state_slots {
        out.block_key(key);
        out.u64(*offset);
        out.u64(*length);
    }
    out.u32(manifest.external_inputs.len() as u32);
    for key in &manifest.external_inputs {
        out.connector_key(key);
    }
    out.u32(manifest.boundary_outputs.len() as u32);
    for (name, source) in &manifest.boundary_outputs {
        out.string(name);
        out.connector_key(source);
    }
    out.u32(manifest.input_definitions.len() as u32);
    for entry in &manifest.input_definitions {
        out.string(&entry.path);
        out.value_type(&entry.value_type);
        for bound in [&entry.min, &entry.max] {
            out.byte(u8::from(bound.is_some()));
            if let Some(value) = bound {
                out.value(value);
            }
        }
    }
    out.0
}

/// The six header bytes that name this build's engine version: major, minor and patch of the
/// package version as little-endian `u16`, a pre-release or build suffix dropped.
fn engine_version_field() -> [u8; 6] {
    let release = env!("CARGO_PKG_VERSION").split(['-', '+']).next().unwrap();
    let mut components = release.split('.').map(|part| part.parse::<u16>().unwrap());
    let mut field = [0u8; 6];
    for pair in field.chunks_exact_mut(2) {
        pair.copy_from_slice(&components.next().unwrap().to_le_bytes());
    }
    assert_eq!(components.next(), None, "major.minor.patch only");
    field
}

/// The identity of the program whose manifest is `manifest`: SHA-256 over the ABI revision, the
/// engine-version field and the canonical manifest bytes.
fn expected_identity(manifest: &[u8]) -> [u8; 32] {
    let mut preimage = 1u32.to_le_bytes().to_vec();
    preimage.extend_from_slice(&engine_version_field());
    preimage.extend_from_slice(manifest);
    Sha256::digest(&preimage).into()
}

/// The export of the vector's program, written by hand.
fn expected_export(manifest: &[u8]) -> Vec<u8> {
    let mut body = ExpectedWriter(Vec::new());
    body.string(MODEL_ID);
    body.u64(manifest.len() as u64);
    body.0.extend_from_slice(manifest);

    let mut bytes = ExpectedWriter(Vec::new());
    bytes.0.extend_from_slice(b"OCEPROG\0");
    bytes.u32(1);
    bytes.u32(1);
    bytes.0.extend_from_slice(&engine_version_field());
    bytes.u64(body.0.len() as u64);
    bytes.0.extend_from_slice(&body.0);
    let checksum = fnv(&bytes.0);
    bytes.0.extend_from_slice(&checksum.to_le_bytes());
    bytes.0
}

/// The production bytes of `manifest`'s export.
fn actual_export(manifest: &ExecutionManifest) -> Vec<u8> {
    let encoded = crate::state_manifest_codec::encode_manifest(manifest).unwrap();
    let length = crate::program_manifest::export_len(MODEL_ID, encoded.len());
    let bytes = crate::program_manifest::encode(1, MODEL_ID, manifest, length).unwrap();
    assert_eq!(bytes.len(), length);
    assert_eq!(bytes.capacity(), length, "the buffer never grows");
    bytes
}

fn portable_manifest() -> ExecutionManifest {
    let mut manifest = vector_manifest();
    manifest.portability = Portability::Portable;
    manifest.blocks[0].class_path = "CDL.Reals.Add".into();
    manifest
}

#[test]
fn the_snapshot_codec_matches_the_independent_complete_vector() {
    for manifest in [vector_manifest(), portable_manifest()] {
        let image = vector_snapshot(&manifest);
        let expected = image.encode();
        let actual = vector_checkpoint(&manifest).to_snapshot().unwrap();
        assert_eq!(actual.as_bytes(), expected);
        let decoded = EngineStateSnapshot::from_bytes(&expected).unwrap();
        assert_eq!(decoded.as_bytes(), expected);
        assert_eq!(decoded.model_id(), MODEL_ID);
        assert_eq!(decoded.portability(), &manifest.portability);
        assert_eq!(decoded.program_identity().digest(), &image.identity);
        assert_eq!(SnapshotImage::of(&decoded).values, image.values);
        assert_eq!(decoded.parts.skipped.to_bits(), image.skipped);
    }
}

#[test]
fn the_manifest_codec_matches_the_independent_complete_vector() {
    for manifest in [vector_manifest(), portable_manifest()] {
        let expected = expected_manifest(&manifest);
        let export = expected_export(&expected);
        assert_eq!(actual_export(&manifest), export);
        let decoded = ProgramManifest::from_bytes(&export).unwrap();
        assert_eq!(decoded.as_bytes(), export);
        assert_eq!(decoded.content(), &manifest);
        assert_eq!(decoded.model_id(), MODEL_ID);
        assert_eq!(decoded.identity().digest(), &expected_identity(&expected));
    }
}

#[test]
fn populated_portable_vectors_are_target_independent() {
    let manifest = portable_manifest();
    let snapshot = vector_checkpoint(&manifest).to_snapshot().unwrap();
    let export = actual_export(&manifest);
    assert_eq!(
        [fnv(snapshot.as_bytes()), fnv(&export)],
        [
            208_929_041_188_881_105_573_216_995_219_445_240_387,
            29_442_496_693_683_374_272_018_843_912_660_718_653
        ]
    );
    assert_eq!(
        snapshot.program_identity().to_string(),
        "5d06861ddb60573a664aec270f3cec4ee90d8c4cc26c5094e5b791b9e8791c88"
    );
}

#[test]
fn a_manifest_with_another_catalogs_enum_members_decodes_and_is_another_program() {
    let live = export_of(1, &vector_manifest()).unwrap();
    let mut manifest = vector_manifest();
    manifest.enums[0].members.swap(0, 1);
    let edited = export_of(1, &manifest).unwrap();
    assert_ne!(edited.identity(), live.identity());
    assert!(matches!(
        edited.compare(&live),
        Err(EngineStateError::IncompatibleExecution { subject, .. })
            if subject == "enum class CDL.Types.SimpleController"
    ));
}

/// Bytes of an execution revision this build does not know still decode, so that the restore and
/// the comparison name the revision.
#[test]
fn an_unknown_execution_revision_decodes_and_refuses_at_restore() {
    let mut manifest = portable_manifest();
    let live = export_of(1, &manifest).unwrap();
    manifest.enums[0].members.swap(0, 1);
    let future = export_of(3, &manifest).unwrap();
    let mut image = vector_snapshot(&manifest);
    image.execution_revision = 3;
    image.claim(&manifest);
    let snapshot = image.decode().unwrap();
    assert_eq!(snapshot.program_identity(), future.identity());

    let mut target = Engine::new();
    target
        .build_model_in_memory(
            oce_model::ModelGraph::new(),
            Some("urn:test:future-revision-target"),
        )
        .unwrap();
    for refused in [
        target.restore_state(&snapshot).unwrap_err(),
        OcError::from(future.compare(&live).unwrap_err()),
    ] {
        assert!(matches!(
            refused,
            OcError::State { source: EngineStateError::IncompatibleExecution { subject, snapshot, target } }
                if subject == "execution-state ABI revision" && snapshot == "3" && target == "1"
        ));
    }
}

#[test]
fn large_unique_future_enum_descriptor_decodes_without_quadratic_duplicate_scanning() {
    let mut manifest = portable_manifest();
    manifest.enums[0].members = (0..20_000)
        .map(|ordinal| Arc::from(format!("member-{ordinal:05}")))
        .collect();
    export_of(3, &manifest).unwrap();
}

/// Only 0 (authored) and 1 (pass-through) spell a block key. 2 was a block's index, in checkpoints
/// that never left a process.
#[test]
fn the_manifest_decoder_rejects_every_other_block_key_tag() {
    let bytes = exported(1, &vector_manifest());
    let mut needle = vec![0];
    needle.extend_from_slice(&("urn:test:block".len() as u32).to_le_bytes());
    needle.extend_from_slice(b"urn:test:block");
    let offset = bytes
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap();
    ProgramManifest::from_bytes(&bytes).unwrap();
    for tag in 2..=u8::MAX {
        let mut edited = bytes.clone();
        edited[offset] = tag;
        reseal(&mut edited);
        assert!(matches!(
            ProgramManifest::from_bytes(&edited),
            Err(EngineStateError::MalformedSnapshot { detail, .. })
                if detail == format!("invalid block-key tag {tag}")
        ));
    }
}
