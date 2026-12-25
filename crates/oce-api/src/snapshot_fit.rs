//! The load-time check that a model has a durable state snapshot (issue #817, owner ruling of
//! 2026-11-28) and that it fits `MAX_SNAPSHOT_BYTES` (issue #815, owner ruling of 2026-11-23): a
//! model that loads has the identities and space needed for a snapshot.
//!
//! **Fail closed.** A model no durable snapshot can be taken of (a block or connector with no
//! authored identity, a value no snapshot carries) is refused with the [`EngineStateError`]
//! `Engine::state_snapshot` would return. No tracked or `open-control-library` CXF document
//! reaches that refusal (measured, issue #817). The same count also refuses a stateful block
//! with no registered state contract. No real load reaches that cause, since a load builds only
//! registry blocks and `oce-blocks` holds every registered stateful class to a contract; it is
//! tested through a test-only block that reports none (`load_identity_refusal_tests.rs`).
//!
//! A snapshot spells a block's IRI in every connector key that names the block (its ports, its
//! wires, the schedule's connector order and drivers) and a boundary input's IRI in every input it
//! drives, so a long identity a document writes once can make the snapshot far larger than the
//! document, and the canonical encoding does not count all of these (an unwired port, a boundary
//! input's targets). The load counts the snapshot the loaded model would write, with the codec's
//! own counting writer, and refuses the load past the cap.
//!
//! **What is counted, and what can grow after the load.** Of a snapshot's fields, the header, the
//! model id, the run state's words (their number is fixed by the model), every connector's value
//! (no connector carries text: no catalog port is a `String`) and the manifest's keys, connectors,
//! schedule and input definitions are fixed when the model loads. Two things can grow:
//! - the previous frame's time, absent before the first frame and 8 bytes after it, which the
//!   check counts as present;
//! - a `String` parameter's value, which the manifest carries, and which a host can lengthen with
//!   `Engine::set_param` and `Engine::resume`: those are the host's own bytes, and a snapshot
//!   after such an edit can still be refused (`SnapshotTooLarge`).
//!
//! The size bound holds unless a host lengthens a `String` parameter. Capture still validates
//! the current state independently of frame admission (including Stage latches, #1051).
//!
//! **What the check costs.** It builds the program record the engine keeps
//! ([`ProgramRecord::build`]): the manifest a snapshot encodes, whose keys share the model's
//! allocations (a pointer each), sorted (two keys naming one block compare by pointer, never by
//! reading the block's IRI) and checked. Its encoding is counted and hashed, never held. The run
//! state's words are counted, not copied.

use oce_diag::{DiagCode, Diagnostic};
use oce_model::resolved_model::DomainKey;
use oce_validate::ValidationError;

use crate::OcError;
use crate::state::{EngineStateError, MAX_SNAPSHOT_BYTES};
use crate::state_manifest::ManifestSource;
use crate::state_program::ProgramRecord;

/// The record of the program a load is about to commit, once its durable state snapshot is known
/// to be possible and to fit: refuse a model no durable snapshot can be taken of, and one whose
/// snapshot, once a frame has run, would take more than `MAX_SNAPSHOT_BYTES`.
///
/// # Errors
/// [`OcError::State`] for a model no durable snapshot can be taken of: the load fails closed on it
/// (issue #817, owner ruling of 2026-11-28) instead of loading a model whose state cannot be
/// continued. It carries [`EngineStateError::IneligibleModel`] for a block or connector with no
/// authored identity, a value no snapshot carries (an enumeration with no descriptor) or a
/// stateful block with no registered state contract (no registry block is one, see the module
/// documentation), and [`EngineStateError::MalformedSnapshot`] at offset 0 for a manifest that the
/// decoder of its own snapshot would refuse. Validation refuses such a graph first, a repeated
/// connection for example, so only a graph that skipped it gets here with one.
/// [`OcError::Validate`] carrying one `resource-limit-exceeded` error naming the length, for a
/// snapshot past the cap.
pub(crate) fn durable_program(
    source: &ManifestSource<'_>,
    model_id: &DomainKey,
) -> Result<ProgramRecord, OcError> {
    let program = match ProgramRecord::build(source, model_id, true) {
        Ok(program) => program,
        // A count or a text past the format's 32-bit fields: there is no length to name.
        Err(EngineStateError::SnapshotTooLarge { .. }) => {
            return Err(past_the_cap("more than 4 GiB"));
        }
        Err(error) => return Err(error.into()),
    };
    let length = program.snapshot_len(true);
    if u64::try_from(length).unwrap_or(u64::MAX) <= MAX_SNAPSHOT_BYTES {
        return Ok(program);
    }
    Err(past_the_cap(&format!("{length} bytes")))
}

fn past_the_cap(length: &str) -> OcError {
    OcError::Validate(ValidationError::from_diagnostics(vec![Diagnostic::error(
        DiagCode::ResourceLimitExceeded,
        format!(
            "the model's durable state snapshot would take {length} once a frame has \
             run, more than the {MAX_SNAPSHOT_BYTES} bytes a snapshot may take (it spells a \
             block's IRI in every connector key and a boundary input's IRI in every input it \
             drives)"
        ),
    )]))
}

#[cfg(test)]
#[path = "snapshot_fit_tests.rs"]
mod tests;
