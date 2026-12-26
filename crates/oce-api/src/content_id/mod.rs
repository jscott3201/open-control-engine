//! The canonical content id (GitHub #470, `docs/design/content-id.md`): one identity for a loaded
//! sequence, `oce:canon1:` and the SHA-256 of the `OCECANON` v1 encoding of the loaded flat graph.
//!
//! [`graph`] reduces the model to sorted, name-keyed records, [`encode`] writes them as canonical
//! bytes and [`hash`] names the bytes. The bytes carry no `BlockId`, `ConnectorId`, declaration
//! order, schedule or instance namespace, so a re-serialized, reordered or re-namespaced document
//! keeps its id, while any parameter bit, name, wiring, class or boundary I/O change moves it.

mod encode;
pub(crate) mod graph;
mod hash;

pub use hash::{ContentId, ContentIdParseError};

use crate::{Engine, OcError};

/// Why a model has no canonical content id.
///
/// A load refuses such a model with [`OcError::ContentId`] carrying the variant (issue #817,
/// owner ruling of 2026-11-28), before any block is constructed, so a model that loads has an id;
/// the one exception is [`Self::TooLarge`], which the load reports as its canonical-encoding
/// budget instead (`resource-limit-exceeded`). Every other variant describes a hand-built model,
/// which no public load path builds; no tracked CXF document reaches one. [`Engine::content_id`]
/// returns them too, for the same reasons; its preconditions (a model loaded, no pending parameter
/// edits) are [`OcError::State`], as for [`Engine::compile_blob`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ContentIdError {
    /// A non-reserved block has no instance IRI, so nothing names it.
    #[error("block {block} has no instance IRI to name it in the canonical graph")]
    #[non_exhaustive]
    UnnamedBlock {
        /// The block's dense index.
        block: u32,
    },
    /// A block's class has no class identity hash in this build's registry.
    #[error("class `{class_path}` is not registered, so it has no class identity hash")]
    #[non_exhaustive]
    UnregisteredClass {
        /// The unregistered class path.
        class_path: String,
    },
    /// An Enum type or value names an enumeration with no descriptor.
    #[error("an enumeration type or value has no descriptor")]
    UnknownEnumClass,
    /// A connector, port or boundary reference does not resolve inside the model, or a reserved
    /// lowering block is wired through an ordinary connection.
    #[error("the model's references are inconsistent")]
    MalformedModel,
    /// A count or length does not fit the encoding's `u32`.
    #[error("the canonical encoding exceeds a u32 count or length")]
    TooLarge,
}

impl Engine {
    /// The canonical content id of the loaded model: `oce:canon1:` and the 64 lowercase hex
    /// digits of the SHA-256 of [`Self::canonical_content_bytes`].
    ///
    /// This is the only place an id is minted. It names the loaded flat graph after flattening,
    /// port binding, grounding and §7.10 unification: boundary inputs and outputs (name, type,
    /// `quantity`, `unit`, `displayUnit`, each input's effective acceptance domain and fan-out),
    /// non-reserved blocks (name, class path, class identity hash, bound parameters sorted by
    /// name) and connections by port index. Instance IRIs enter without their namespace (the IRI
    /// up to its last `#`, `/` or `:`). Authored order, `SemanticPoint` records, an authoring
    /// tool's provenance id (`derived_from`), comments, the root `@type` and label, internal
    /// connector IRIs and attributes, output bounds, `nominal`, `unbounded`, dense ids and the
    /// schedule never enter it.
    ///
    /// Equal ids from one engine build promise the same outputs and per-block state for every
    /// successful frame given the same named inputs, and the same refusals; they do not promise
    /// byte-identical blobs, equal point inventories or interchangeable state snapshots
    /// (`docs/design/content-id.md`, "What equal ids promise"). A pure read: no engine state
    /// changes. Frames executed do not move the id; parameter edits applied by a resume do.
    ///
    /// # Errors
    /// [`OcError::State`] when no model is loaded or parameter edits are pending (the same
    /// preconditions as [`Self::compile_blob`]); [`OcError::ContentId`] for a model with no id
    /// ([`ContentIdError`]), which a load refuses (issue #817): of the reasons, only
    /// [`ContentIdError::TooLarge`] can arise after a load, when [`Self::resume`] has applied an
    /// edit that lengthens a `String` parameter past what the encoding's `u32` lengths carry.
    ///
    /// # Memory
    /// The bytes are written straight into the hash and never held, so minting an id costs the
    /// sorted records alone: each holds its names borrowed from the model, whatever their length
    /// and however many records repeat them (issue #811). [`Self::canonical_content_bytes`]
    /// returns the same bytes whole.
    pub fn content_id(&self) -> Result<ContentId, OcError> {
        self.capture_preconditions()?;
        let graph = graph::canonical_graph(&self.model, &self.io)?;
        Ok(ContentId::from_digest(encode::digest(&graph)?))
    }

    /// The canonical bytes [`Self::content_id`] hashes, intended for recomputing the SHA-256
    /// independently or for diagnostics (seeing what the id covers). They are opaque: hash them or
    /// compare them for equality, and do not parse or build them. No decoder is provided or
    /// promised, and before 1.0.0 the layout can change with any engine version. The id text stays
    /// `oce:canon1:` when it does, so compare ids and bytes only between engines of one version
    /// (`docs/host-responsibilities.md`, "Stored bytes are opaque"). Allocates one
    /// `Vec<u8>` for the bytes (plus the sorted records it writes them from), and the bytes spell a
    /// block's name in every record that names it: about one copy of a long name per reference to
    /// it, which the load holds to 4 MiB (`MAX_CANONICAL_ENCODING_BYTES`, issue #815); no
    /// engine state changes.
    ///
    /// # Errors
    /// As [`Self::content_id`].
    pub fn canonical_content_bytes(&self) -> Result<Vec<u8>, OcError> {
        self.capture_preconditions()?;
        let graph = graph::canonical_graph(&self.model, &self.io)?;
        Ok(encode::encode(&graph)?)
    }
}

/// The most bytes a loaded model's canonical encoding may take: 4 MiB (4,194,304), ruled by the
/// owner on 2026-11-23 (issue #815).
///
/// The encoding spells a block's name in every record that names it, so a long name a document
/// writes once under a `@context` prefix can make it far larger than the document. A content id
/// and a blob's id hash it, and `canonical_content_bytes` returns it. The largest tracked or
/// `open-control-library` model encodes 64,458 bytes.
pub(crate) const MAX_CANONICAL_ENCODING_BYTES: usize = 4 * 1024 * 1024;

/// The load's check of a model's canonical encoding: refuse a model that has no content id, and
/// one whose encoding would take more than [`MAX_CANONICAL_ENCODING_BYTES`].
///
/// The length is counted from the model's records in the order it lists them, never encoded,
/// sorted or hashed: the check costs the records (one for each block, wire, boundary target and
/// boundary output, each a fixed size) and a walk of each name where the model spells it. The
/// records are the ones [`Engine::content_id`] sorts and hashes, built by the same function, so
/// this check fails exactly where minting the id would.
///
/// # Errors
/// [`OcError::ContentId`] carrying the [`ContentIdError`] [`Engine::content_id`] would return, for
/// a model with no content id (an unnamed block, an unregistered class, an enumeration with no
/// descriptor, an inconsistent reference): the load fails closed on it (issue #817, owner ruling
/// of 2026-11-28) instead of loading a model it cannot name. [`OcError::Validate`] carrying one
/// `resource-limit-exceeded` error naming the length, for an encoding past the budget or past a
/// `u32` count ([`ContentIdError::TooLarge`]).
pub(crate) fn check_canonical_encoding(
    model: &oce_model::ModelGraph,
    io: &crate::io::IoInventory,
) -> Result<(), OcError> {
    let length = match graph::unsorted_graph(model, io).and_then(|graph| encode::length(&graph)) {
        Ok(length) => length,
        // Past `u32` is past the budget too.
        Err(ContentIdError::TooLarge) => usize::MAX,
        Err(error) => return Err(OcError::ContentId(error)),
    };
    if length <= MAX_CANONICAL_ENCODING_BYTES {
        return Ok(());
    }
    let length = if length == usize::MAX {
        "more than 4 GiB".to_owned()
    } else {
        format!("{length} bytes")
    };
    Err(OcError::Validate(
        oce_validate::ValidationError::from_diagnostics(vec![oce_diag::Diagnostic::error(
            oce_diag::DiagCode::ResourceLimitExceeded,
            format!(
                "the model's canonical encoding, which its content id hashes, would take \
                 {length}, more than the {MAX_CANONICAL_ENCODING_BYTES} bytes a model may take \
                 (it spells a block's name in every record that names it)"
            ),
        )]),
    ))
}

#[cfg(test)]
mod canonical_reference;
#[cfg(test)]
mod canonical_reference_tests;
#[cfg(test)]
mod topology_agreement_tests;
