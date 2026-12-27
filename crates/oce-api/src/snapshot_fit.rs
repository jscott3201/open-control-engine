//! The load-time check that a model's state can be captured (issue #817, owner ruling of
//! 2026-11-28) and that its program manifest and its snapshots fit `MAX_SNAPSHOT_BYTES` (issue
//! #815, owner ruling of 2026-11-23): a model that loads has the identities and the space both
//! need.
//!
//! **Fail closed.** A model no durable snapshot can be taken of (a block or connector with no
//! authored identity, a connector of a type no snapshot carries) is refused with the
//! [`EngineStateError`] that names the reason. No tracked or `open-control-library` CXF document
//! reaches that refusal (measured, issue #817). The same check also refuses a stateful block
//! with no registered state contract. No real load reaches that cause, since a load builds only
//! registry blocks and `oce-blocks` holds every registered stateful class to a contract; it is
//! tested through a test-only block that reports none (`load_identity_refusal_tests.rs`).
//!
//! **Two lengths, each against the cap.** The manifest spells a block's IRI in every connector key
//! that names the block (its ports, its wires, the schedule's connector order and drivers) and a
//! boundary input's IRI in every input it drives, so a long identity a document writes once can
//! make the manifest far larger than the document, and the canonical encoding does not count all of
//! these (an unwired port, a boundary input's targets). The load counts the export the loaded
//! model would write and refuses it past the cap. A snapshot holds none of those names. Its length
//! is compared too, although no program whose manifest fits can reach the cap with it: the state
//! words are held to 32 MiB (`oce_graph::MAX_STATE_WORDS`), and a connector takes at most 9 bytes
//! of a snapshot and at least 31 of a manifest.
//!
//! **What can grow after the load.** The length of a snapshot is fixed until a `resume` with
//! edits, which can size a block's state and is held to the same state words. The manifest also
//! carries the value of a `String` parameter, which a host can lengthen with `Engine::set_param`
//! and `Engine::resume`. Those are the host's own bytes: every capture still works, and only the
//! export refuses (`SnapshotTooLarge`).
//!
//! **What the check costs.** It builds the program record the engine keeps
//! ([`ProgramRecord::build`]): the manifest, whose keys share the model's allocations (a pointer
//! each), sorted (two keys naming one block compare by pointer, never by reading the block's IRI),
//! checked, counted, hashed and dropped. Its encoding is never held. The count adds lengths and
//! reads no name, and a program past the cap is refused before the hash, so no load hashes more
//! than the cap.

use oce_diag::{DiagCode, Diagnostic};
use oce_model::resolved_model::DomainKey;
use oce_validate::ValidationError;

use crate::OcError;
use crate::state::{EngineStateError, MAX_SNAPSHOT_BYTES};
use crate::state_manifest::ManifestSource;
use crate::state_program::ProgramRecord;

/// The record of the program a load is about to commit, once its state is known to have a snapshot
/// and both its manifest and its snapshots to fit `MAX_SNAPSHOT_BYTES`.
///
/// # Errors
/// [`OcError::State`] for a model no durable snapshot can be taken of: the load fails closed on it
/// (issue #817, owner ruling of 2026-11-28) instead of loading a model whose state cannot be
/// continued. It carries [`EngineStateError::IneligibleModel`] for a block or connector with no
/// authored identity, a connector or a value no snapshot carries (a String connector, an
/// enumeration with no descriptor) or a stateful block with no registered state contract (no
/// registry block is one, see the module documentation), and
/// [`EngineStateError::MalformedSnapshot`] at offset 0 for a manifest that its own decoder would
/// refuse. Validation refuses such a graph first, a repeated connection for example, so only a
/// graph that skipped it gets here with one.
/// [`OcError::Validate`] carrying one `resource-limit-exceeded` error naming the length, for a
/// manifest or a snapshot past the cap.
pub(crate) fn durable_program(
    source: &ManifestSource<'_>,
    model_id: &DomainKey,
) -> Result<ProgramRecord, OcError> {
    ProgramRecord::build(source, model_id, |export, snapshot| {
        check_lengths(export, snapshot, MAX_SNAPSHOT_BYTES)
    })
    .map_err(|error| match error {
        // A count or a text past the format's 32-bit fields: there is no length to name.
        OcError::State {
            source: EngineStateError::SnapshotTooLarge { .. },
        } => manifest_past("more than 4 GiB", MAX_SNAPSHOT_BYTES),
        error => error,
    })
}

/// Compare both lengths with `cap`, which is `MAX_SNAPSHOT_BYTES` but for a test: with the real
/// cap the first comparison refuses every program the second would.
fn check_lengths(export: usize, snapshot: usize, cap: u64) -> Result<(), OcError> {
    let past = |length: usize| u64::try_from(length).unwrap_or(u64::MAX) > cap;
    if past(export) {
        return Err(manifest_past(&format!("{export} bytes"), cap));
    }
    if past(snapshot) {
        return Err(refused(format!(
            "a state snapshot of the model would take {snapshot} bytes, more than the {cap} bytes \
             a snapshot may take"
        )));
    }
    Ok(())
}

fn manifest_past(length: &str, cap: u64) -> OcError {
    refused(format!(
        "the model's program manifest would take {length}, more than the {cap} bytes it may take \
         (it spells a block's IRI in every connector key and a boundary input's IRI in every input \
         it drives)"
    ))
}

fn refused(message: String) -> OcError {
    OcError::Validate {
        source: ValidationError::from_diagnostics(vec![Diagnostic::error(
            DiagCode::ResourceLimitExceeded,
            message,
        )]),
    }
}

#[cfg(test)]
#[path = "snapshot_fit_tests.rs"]
mod tests;
