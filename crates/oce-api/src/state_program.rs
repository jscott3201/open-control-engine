//! The program record: what a loaded program is to the state of its runs, built once and shared.
//!
//! A load builds the record as its last refusal. The seed the engine becomes, that seed's children
//! and every checkpoint they take count references to it. A `resume` with edits builds another,
//! from the edited parameters. So one record under an engine and a checkpoint proves one program
//! without comparing anything, which one shared schedule does not: a `resume` changes parameters
//! and keeps the schedule.
//!
//! **It is never edited, and it holds no graph, no block and no authored name but the model id.**
//! The execution manifest it is built from is assembled, checked, hashed and dropped. What stays is
//! the hash ([`ProgramIdentity`]), the order the manifest lists the connectors in, the placement,
//! the declared frame period and three counts. A checkpoint therefore keeps no engine alive and
//! encodes after its engine is gone. [`crate::Engine::program_manifest`] assembles the names again
//! for a host that asks.
//!
//! **Building it makes every check of the manifest's content that decoding an exported manifest
//! makes** ([`validate_manifest`]), so an engine holds no program whose own manifest the decoder
//! would refuse as malformed or non-canonical. What stays with the decoder is its allocation
//! budget.

use std::sync::Arc;

use oce_blocks::FramePeriod;
use oce_model::Value;
use oce_model::resolved_model::DomainKey;

use crate::engine::Engine;
use crate::program_identity::{NamedProgram, ProgramIdentity, identify};
use crate::program_manifest::export_len;
use crate::state::{EXECUTION_ABI_REVISION, EngineStateError};
use crate::state_codec::{MODEL_ID_BYTES, cut_text, snapshot_len, value_len};
use crate::state_manifest::{AssembledManifest, ManifestSource, assemble_manifest};
use crate::state_manifest_codec::manifest_len;
use crate::state_manifest_validation::validate_manifest;
use crate::state_snapshot::StatePortability;

/// The offset a refusal names while a record is built: there are no bytes yet.
const NO_BYTES: u64 = 0;

/// Admits every length ([`ProgramRecord::build`]).
pub(crate) fn any_length(_export: usize, _snapshot: usize) -> Result<(), EngineStateError> {
    Ok(())
}

/// What a loaded program is, for naming, ordering and comparing the state of its runs.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone, PartialEq))]
pub(crate) struct ProgramRecord {
    /// The model's diagnostic id. Not part of the identity: two programs that differ in it alone
    /// take each other's state.
    pub(crate) model_id: DomainKey,
    /// Which program this is. Equal identities are one program.
    pub(crate) identity: ProgramIdentity,
    /// Where the program's state may be restored. The identity covers it too.
    pub(crate) placement: StatePortability,
    /// The frame period the program's blocks were built for. The identity does not cover it, only
    /// the state lengths it gave the moving windows, so it has a check of its own
    /// ([`Self::check_frame_period`]).
    pub(crate) frame_period: Option<FramePeriod>,
    /// The dense index of each connector, in the order the manifest lists them: a permutation of
    /// `0..connector_order.len()`.
    connector_order: Box<[u32]>,
    /// The words of the program's run state.
    state_words: usize,
    /// The length of the canonical manifest.
    manifest_len: usize,
    /// The length of every snapshot of this program's state.
    snapshot_len: usize,
}

impl ProgramRecord {
    /// The record of the program `source` lends, named `model_id`.
    ///
    /// `admit` takes the lengths of the program's export and of its snapshots, in this order. It is
    /// asked once both are counted and **before anything is hashed**: counting costs the
    /// manifest's records, hashing costs its bytes, and a document can make those thousands of
    /// times as many as its own. A load refuses there what passes its cap. A `resume` admits every
    /// length ([`any_length`]), because only the host's own parameter text can have added to it.
    ///
    /// # Errors
    /// [`EngineStateError::IneligibleModel`] for a model no snapshot can be taken of;
    /// [`EngineStateError::MalformedSnapshot`] at offset 0 for a manifest its decoder would refuse;
    /// [`EngineStateError::SnapshotTooLarge`] when a count or a text passes the format's 32-bit
    /// fields, because the manifest has no bytes to count then; and what `admit` returns.
    pub(crate) fn build<E: From<EngineStateError>>(
        source: &ManifestSource<'_>,
        model_id: &DomainKey,
        admit: impl FnOnce(usize, usize) -> Result<(), E>,
    ) -> Result<Self, E> {
        let assembled = assemble_manifest(source)?;
        Self::of_manifest(assembled, source, model_id, admit)
    }

    /// The record of the manifest assembled from `source`, checked.
    pub(crate) fn of_manifest<E: From<EngineStateError>>(
        assembled: AssembledManifest,
        source: &ManifestSource<'_>,
        model_id: &DomainKey,
        admit: impl FnOnce(usize, usize) -> Result<(), E>,
    ) -> Result<Self, E> {
        let AssembledManifest {
            manifest,
            connector_order,
        } = assembled;
        let mut values = 0_usize;
        for (index, connector) in source.model.connectors.iter().enumerate() {
            let length = value_len(connector.value_type).ok_or_else(|| {
                EngineStateError::IneligibleModel {
                    subject: crate::state_manifest::connector_subject(source.model, index),
                    detail: "connector is a String, which no state snapshot carries".into(),
                }
            })?;
            values = values.saturating_add(length);
        }
        validate_manifest(&manifest, NO_BYTES, true)?;
        let manifest_len = manifest_len(&manifest)?;
        let state_words = source.state.words.len();
        let snapshot_len = snapshot_len(
            &manifest.portability,
            model_id.as_str(),
            values,
            state_words,
        );
        admit(export_len(model_id.as_str(), manifest_len), snapshot_len)?;
        Ok(Self {
            model_id: model_id.clone(),
            identity: identify(EXECUTION_ABI_REVISION, &manifest)?,
            placement: manifest.portability,
            frame_period: source.frame_period,
            connector_order,
            state_words,
            manifest_len,
            snapshot_len,
        })
    }

    /// A record of no engine, for a state that no loadable model has.
    #[cfg(test)]
    pub(crate) fn forged(
        identity: ProgramIdentity,
        placement: StatePortability,
        model_id: DomainKey,
        connectors: Vec<(u32, oce_model::ValueType)>,
        state_words: usize,
    ) -> Self {
        let values = connectors
            .iter()
            .map(|(_, value_type)| value_len(*value_type).expect("a type a snapshot carries"))
            .sum();
        Self {
            snapshot_len: snapshot_len(&placement, model_id.as_str(), values, state_words),
            model_id,
            identity,
            placement,
            frame_period: None,
            connector_order: connectors.into_iter().map(|(dense, _)| dense).collect(),
            state_words,
            manifest_len: 0,
        }
    }

    /// The length of a snapshot of this program's state: the same for every state, before the
    /// first frame too.
    pub(crate) fn snapshot_len(&self) -> usize {
        self.snapshot_len
    }

    /// The length of the program's exported manifest, past the cap too.
    pub(crate) fn export_len(&self) -> usize {
        export_len(self.model_id.as_str(), self.manifest_len)
    }

    pub(crate) fn connector_count(&self) -> usize {
        self.connector_order.len()
    }

    /// The dense index of each connector, in the order of the manifest.
    pub(crate) fn dense_order(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.connector_order.iter().map(|&dense| dense as usize)
    }

    /// `values`, which are in dense connector order, in the order of the manifest, each beside its
    /// dense index. A connector without a value gives `None`.
    pub(crate) fn in_manifest_order<'a>(
        &'a self,
        values: &'a [Value],
    ) -> impl Iterator<Item = (usize, Option<&'a Value>)> + 'a {
        self.dense_order().map(|dense| (dense, values.get(dense)))
    }

    /// Refuse state that was captured with another declared frame period, or with one where this
    /// program has none. Both restores ask this before [`Self::check_identity`]: a period changes
    /// the state lengths of moving windows, which the identity covers, so a refusal by the identity
    /// would not name the cause. It holds for a program without a window too.
    ///
    /// # Errors
    /// [`EngineStateError::FramePeriodMismatch`].
    pub(crate) fn check_frame_period(
        &self,
        frame_period: Option<FramePeriod>,
    ) -> Result<(), EngineStateError> {
        // Equal periods have equal bits.
        if frame_period == self.frame_period {
            return Ok(());
        }
        Err(EngineStateError::FramePeriodMismatch {
            snapshot: frame_period,
            target: self.frame_period,
        })
    }

    /// Refuse the state of another program, by its identity. The model ids are for the message.
    ///
    /// # Errors
    /// [`EngineStateError::ProgramMismatch`].
    pub(crate) fn check_identity(
        &self,
        identity: ProgramIdentity,
        model_id: &str,
    ) -> Result<(), EngineStateError> {
        if identity == self.identity {
            return Ok(());
        }
        let named = |identity, model_id| {
            Box::new(NamedProgram {
                identity,
                model_id: cut_text(model_id, MODEL_ID_BYTES).to_owned(),
            })
        };
        Err(EngineStateError::ProgramMismatch {
            snapshot: named(identity, model_id),
            target: named(self.identity, self.model_id.as_str()),
        })
    }

    /// `values`, in the dense connector order of `source`, in this program's dense order. The two
    /// must be one program ([`Self::check_identity`]).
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

    /// Refuse a state with another number of connector values than the program has connectors.
    pub(crate) fn check_value_count(&self, count: usize) -> Result<(), EngineStateError> {
        let expected = self.connector_count();
        if count == expected {
            return Ok(());
        }
        Err(crate::state_diagnostics::incompatible(
            "connector value count",
            &count,
            &expected,
        ))
    }

    /// Refuse a state with another number of words than the program's.
    pub(crate) fn check_word_count(&self, count: usize) -> Result<(), EngineStateError> {
        if count == self.state_words {
            return Ok(());
        }
        crate::state::invalid_global("state word count differs from loaded model")
    }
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
