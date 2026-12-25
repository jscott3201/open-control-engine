//! The program record: the execution manifest of a loaded program, its identity and the order of
//! its connectors, built once and shared.
//!
//! A load builds the record as its last refusal. The seed the engine becomes, that seed's children
//! and every checkpoint they take count references to it. A `resume` with edits builds another,
//! from the edited parameters. So one record under an engine and a checkpoint proves one program
//! without comparing anything, which one shared schedule does not: a `resume` changes parameters
//! and keeps the schedule.
//!
//! **It is never edited, and it holds neither the graph nor the blocks.** A checkpoint therefore
//! keeps no engine alive and encodes after its engine is gone, and a `resume` can still edit a
//! graph that nothing else holds in place. The record shares the names of the graph it was built
//! from, not the graph.
//!
//! **Building it makes every check of the manifest's content that decoding a snapshot makes**
//! ([`validate_manifest`]), so an engine holds no program whose own snapshot the decoder would
//! refuse as malformed or non-canonical. What stays with the decoder is its allocation budget.

use std::sync::Arc;

use oce_graph::RunState;
use oce_model::Value;
use oce_model::resolved_model::DomainKey;

use crate::engine::Engine;
use crate::state::{
    ConnectorKey, EXECUTION_ABI_REVISION, EngineStateError, ExecutionManifest, MAX_SNAPSHOT_BYTES,
    WireValue,
};
use crate::state_codec::{SnapshotFields, counted_snapshot_len};
use crate::state_manifest::{
    AssembledManifest, ManifestSource, assemble_manifest, compare_manifests, manifest_identity,
};
use crate::state_manifest_validation::validate_manifest;

/// The offset a refusal names while a record is built: there are no bytes yet.
const NO_BYTES: u64 = 0;

/// The bytes the previous frame's time takes once a frame has run: absent from a snapshot taken
/// before the first frame, present in every later one.
const PREVIOUS_TIME_BYTES: usize = 8;

/// What a loaded program is, for naming, ordering and comparing the state of its runs.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone, PartialEq))]
pub(crate) struct ProgramRecord {
    /// The model's diagnostic id. Not part of the identity: two programs that differ in it alone
    /// take each other's state.
    pub(crate) model_id: DomainKey,
    /// The canonical manifest, held whole because a snapshot's bytes carry it.
    pub(crate) manifest: ExecutionManifest,
    /// The execution fingerprint of `manifest`, or `None` when the manifest alone is past
    /// `MAX_SNAPSHOT_BYTES`. Only a host's `String` parameter gets a loaded program there. It has
    /// no snapshot and no checkpoint, so its identity is never needed.
    fingerprint: Option<u128>,
    /// The dense index of each connector of `manifest.connectors`, in that order: a permutation
    /// of `0..manifest.connectors.len()`.
    connector_order: Box<[u32]>,
    /// The encoded length of `manifest`.
    manifest_len: usize,
    /// The length of a snapshot taken before the first frame.
    initial_snapshot_len: usize,
}

impl ProgramRecord {
    /// The record of the program `source` lends, named `model_id`.
    ///
    /// Every key is durable, as snapshot bytes need, when `durable`. Otherwise an unnamed block
    /// is keyed by its index. No loaded engine holds such a block, because the load refuses it.
    ///
    /// # Errors
    /// [`EngineStateError::IneligibleModel`] for a model no snapshot can be taken of;
    /// [`EngineStateError::MalformedSnapshot`] at offset 0 for a manifest the decoder would refuse;
    /// [`EngineStateError::SnapshotTooLarge`] when a count or a text passes the format's 32-bit
    /// fields. A snapshot past `MAX_SNAPSHOT_BYTES` is not an error here: the load reads the
    /// length ([`Self::snapshot_len`]), and a capture checks it.
    pub(crate) fn build(
        source: &ManifestSource<'_>,
        model_id: &DomainKey,
        durable: bool,
    ) -> Result<Self, EngineStateError> {
        let assembled = assemble_manifest(source, durable)?;
        Self::of_manifest(assembled, source.state, model_id, !durable)
    }

    /// The record of an assembled manifest, checked, whose connectors hold `state`'s values.
    pub(crate) fn of_manifest(
        assembled: AssembledManifest,
        state: &RunState,
        model_id: &DomainKey,
        allow_dense: bool,
    ) -> Result<Self, EngineStateError> {
        let AssembledManifest {
            manifest,
            connector_order,
        } = assembled;
        validate_manifest(&manifest, NO_BYTES, true)?;
        // Nothing is encoded: a load costs the manifest's records, not the bytes they would take.
        let (manifest_len, fingerprint) = manifest_identity(&manifest, allow_dense)?;
        let values = keyed_values(&manifest, &connector_order, &state.values)?;
        let initial_snapshot_len = counted_snapshot_len(
            &SnapshotFields {
                execution_revision: EXECUTION_ABI_REVISION,
                fingerprint: fingerprint.unwrap_or_default(),
                model_id: model_id.as_str(),
                state_t: 0,
                prev_t: None,
                manifest: &manifest,
                values: &values,
                words: &[],
                skipped: 0,
            },
            allow_dense,
            manifest_len,
            state.words.len(),
        )?;
        Ok(Self {
            model_id: model_id.clone(),
            manifest,
            fingerprint,
            connector_order,
            manifest_len,
            initial_snapshot_len,
        })
    }

    /// The program's execution fingerprint.
    ///
    /// # Errors
    /// [`EngineStateError::SnapshotTooLarge`] with the manifest's length when the manifest alone
    /// is past `MAX_SNAPSHOT_BYTES`: the program has no snapshot, no checkpoint and no restore.
    pub(crate) fn fingerprint(&self) -> Result<u128, EngineStateError> {
        self.fingerprint
            .ok_or_else(|| EngineStateError::SnapshotTooLarge {
                actual_bytes: u64::try_from(self.manifest_len).unwrap_or(u64::MAX),
                max_bytes: MAX_SNAPSHOT_BYTES,
            })
    }

    /// The length of a snapshot of this program's state, counted, past the cap too: 8 bytes more
    /// once a frame has run (`previous_time`), and otherwise the same for every state. A value of
    /// `String` type could change it, but no block has such a port. Encoding checks the cap again.
    pub(crate) fn snapshot_len(&self, previous_time: bool) -> usize {
        let previous_time = if previous_time {
            PREVIOUS_TIME_BYTES
        } else {
            0
        };
        self.initial_snapshot_len.saturating_add(previous_time)
    }

    /// Each of `values`, in dense connector order, under its key, in the order the bytes hold them.
    ///
    /// # Errors
    /// [`EngineStateError::IneligibleModel`] for a connector with no value and for a value of an
    /// enumeration with no descriptor.
    pub(crate) fn keyed_values(
        &self,
        values: &[Value],
    ) -> Result<Vec<(ConnectorKey, WireValue)>, EngineStateError> {
        keyed_values(&self.manifest, &self.connector_order, values)
    }

    /// The dense index of the connector `key` names, if the program has it.
    pub(crate) fn dense_of(&self, key: &ConnectorKey) -> Option<usize> {
        let connectors = &self.manifest.connectors;
        let position = connectors.binary_search_by(|entry| entry.key.cmp(key));
        Some(self.connector_order[position.ok()?] as usize)
    }

    /// Refuse the state of another program: compare its manifest and fingerprint with this, the
    /// target's.
    ///
    /// # Errors
    /// [`EngineStateError::IncompatibleExecution`] naming the first difference.
    /// [`EngineStateError::SnapshotTooLarge`] as [`Self::fingerprint`] returns it.
    pub(crate) fn check_same_program(
        &self,
        manifest: &ExecutionManifest,
        fingerprint: u128,
    ) -> Result<(), EngineStateError> {
        let target = self.fingerprint()?;
        compare_manifests(manifest, &self.manifest)?;
        if fingerprint != target {
            return Err(crate::state_diagnostics::incompatible(
                "execution fingerprint",
                &fingerprint,
                &target,
            ));
        }
        Ok(())
    }

    /// `values`, in the dense connector order of `source`, in this program's dense order. The two
    /// must be one program ([`Self::check_same_program`]).
    ///
    /// # Errors
    /// [`EngineStateError::IncompatibleExecution`] when `values` has another length.
    pub(crate) fn reordered(
        &self,
        source: &Self,
        values: &[Value],
    ) -> Result<Vec<Value>, EngineStateError> {
        self.check_value_count(values.len())?;
        // Every entry is replaced: both orders are permutations of the same range.
        let mut reordered = vec![Value::Boolean(false); values.len()];
        for (&from, &to) in source.connector_order.iter().zip(&self.connector_order) {
            reordered[to as usize] = values[from as usize].clone();
        }
        Ok(reordered)
    }

    /// Refuse an image with another number of connector values than the program has connectors.
    pub(crate) fn check_value_count(&self, count: usize) -> Result<(), EngineStateError> {
        let expected = self.connector_order.len();
        if count == expected {
            return Ok(());
        }
        Err(crate::state_diagnostics::incompatible(
            "connector value count",
            &count,
            &expected,
        ))
    }
}

/// [`ProgramRecord::keyed_values`] before the record exists.
fn keyed_values(
    manifest: &ExecutionManifest,
    connector_order: &[u32],
    values: &[Value],
) -> Result<Vec<(ConnectorKey, WireValue)>, EngineStateError> {
    let mut keyed = Vec::with_capacity(connector_order.len());
    for (entry, &dense) in manifest.connectors.iter().zip(connector_order) {
        let value =
            values
                .get(dense as usize)
                .ok_or_else(|| EngineStateError::IneligibleModel {
                    subject: format!("connector#{dense}"),
                    detail: "connector has no run-state value".into(),
                })?;
        keyed.push((entry.key.clone(), WireValue::from_value(value)?));
    }
    Ok(keyed)
}

impl Engine {
    /// The record of the loaded program.
    ///
    /// # Errors
    /// [`EngineStateError::NoLoadedModel`] before the first successful load.
    pub(crate) fn program(&self) -> Result<&Arc<ProgramRecord>, EngineStateError> {
        self.program.as_ref().ok_or(EngineStateError::NoLoadedModel)
    }
}

#[cfg(test)]
#[path = "state_program_tests.rs"]
mod tests;
