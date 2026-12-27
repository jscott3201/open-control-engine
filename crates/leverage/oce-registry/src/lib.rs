#![forbid(unsafe_code)]
//! Offline verification of Open Control Library bundles. Parse the whole [Index],
//! [resolve](Index::resolve) a stamped selector, then [verify](Resolved::verify)
//! its downloaded files before publishing any of them.

mod index;
mod paths;
mod stored;
mod verify;

pub use index::{File, Index, Pair, Resolved, Selector};
pub use verify::{VerificationError, Verified};

/// Machine-readable structural contract; the reader also checks ordering and relations.
pub const REGISTRY_SCHEMA: &str = include_str!("../schema/registry.schema.json");
/// Maximum decompressed index length, in bytes.
pub const MAX_INDEX_BYTES: usize = 8 << 20;
/// Maximum decompressed file length, in bytes.
pub const MAX_FILE_BYTES: usize = 16 << 20;
/// Maximum decompressed total per bundle, in bytes.
pub const MAX_BUNDLE_BYTES: usize = 64 << 20;

macro_rules! refusals {
    ($($name:ident => $code:literal, $detail:literal;)*) => {
        /// Closed registry findings and errors. Transport and publication belong to the caller.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[non_exhaustive]
        pub enum Refusal {
            $(#[doc = $detail] $name,)*
        }
        impl Refusal {
            /// Registry-owned report codes in the design note's table order.
            pub const CODES: &'static [&'static str] = &[$($code,)*];
            /// Report codes and explanations for command vocabulary listings.
            pub const MEANINGS: &'static [(&'static str, &'static str)] = &[$(($code, $detail),)*];
            /// Stable `oce-report/1` code.
            pub fn code(self) -> &'static str {
                match self { $(Self::$name => $code,)* }
            }
        }
        impl std::fmt::Display for Refusal {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(match self { $(Self::$name => $detail,)* })
            }
        }
    }
}
refusals! {
    IdNotFound => "id-not-found", "No row has the requested id.";
    Unstamped => "unstamped", "The requested bundle is a draft.";
    ContentIdMismatch => "content-id-mismatch", "The requested content id differs from the stamp.";
    InvalidSelector => "invalid-selector", "Expected a bundle id and canonical content id separated by @.";
    InvalidIndex => "invalid-index", "Malformed, incomplete or noncanonical registry index.";
    UnsafePath => "unsafe-path", "Unsafe or conflicting registry path.";
    LimitExceeded => "fetch-limit-exceeded", "A registry resource bound was exceeded.";
    MissingBase => "missing-base", "The requested provenance chain names an absent base.";
    UnstampedBase => "unstamped-base", "A draft cannot serve as a base.";
    BaseCycle => "base-cycle", "The requested provenance chain contains a cycle.";
    InvalidBundle => "invalid-bundle", "The bundle violates the file, provenance or vector contract.";
    FileMismatch => "file-mismatch", "The supplied files differ from the manifest.";
    StampMismatch => "stamp-mismatch", "The stamp disagrees with the index or vector set.";
    EmitMismatch => "emit-mismatch", "Authored text does not reproduce the downloaded CXF.";
    GraphIdMismatch => "graph-id-mismatch", "The engine computed a different graph id.";
    ReceiptMismatch => "receipt-mismatch", "The stored receipt does not attest this bundle.";
    VerificationFailed => "verification-failed", "Engine verification refused or failed the library bar.";
}
impl std::error::Error for Refusal {}
impl Refusal {
    /// One for a clean miss (finding), two for an error.
    pub fn exit_code(self) -> u8 {
        match self {
            Self::IdNotFound | Self::Unstamped | Self::ContentIdMismatch => 1,
            _ => 2,
        }
    }
}
