//! The IRI scheme (authoring note, "Identity"; decisions 6 and 10).
//!
//! The root is the namespace followed by the optionally qualified sequence name. Every other
//! node is named `{root}.{local}`, where `local` is a declared name, `block.param` or
//! `block.port`. Stripping the root prefix from an engine diagnostic's subject therefore yields
//! the model path, which is how stage 2 maps a diagnostic back ([`Scheme::model_path`]). Block
//! classes are named under the fixed class base [`CLASS_BASE`], independent of the instance
//! namespace, because the engine's class bridge reads only the fragment after the last `#`.

/// The default instance namespace.
pub const DEFAULT_NAMESPACE: &str = "urn:oce:author:";

/// The longest namespace [`crate::EmitOptions`] accepts, in bytes.
pub const MAX_NAMESPACE_BYTES: usize = 256;

/// The class base every block `@type` is written under (decision 10):
/// `http://example.org#Buildings.Controls.OBC.<class_path>`.
pub const CLASS_BASE: &str = "http://example.org#Buildings.Controls.OBC.";

/// The prefix of a full enumeration member or enumeration class path in CXF.
pub(crate) const MODELICA_PACKAGE: &str = "Buildings.Controls.OBC.";

/// The `S231` context IRI: the namespace the engine's exporter binds and its importer reads.
pub(crate) const S231_IRI: &str = "http://data.ashrae.org/S231#";

/// The property naming the software that wrote a document (OBC §8.4; `CXF-Core.jsonld` declares
/// it with domain `S231:Block` and range `S231:String`).
pub(crate) const TRANSLATION_SOFTWARE_KEY: &str = "S231:translationSoftware";

/// The property naming that software's version.
pub(crate) const TRANSLATION_SOFTWARE_VERSION_KEY: &str = "S231:translationSoftwareVersion";

/// The software name the emitter writes on the root node, the same name the engine's exporter
/// writes.
pub(crate) const TRANSLATION_SOFTWARE: &str = "open-control-engine";

/// The software version the emitter writes: this crate's package version, which is the workspace
/// version. Every emitted document changes when it does.
pub(crate) const TRANSLATION_SOFTWARE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The XML Schema double datatype IRI a Real literal is typed with.
pub(crate) const XSD_DOUBLE: &str = "http://www.w3.org/2001/XMLSchema#double";

/// The prefix the emitted `@context` binds to [`S231_IRI`].
pub(crate) const S231_PREFIX: &str = "S231";

/// Why a namespace is refused, if it is: it must be non-empty, at most
/// [`MAX_NAMESPACE_BYTES`] bytes of printable ASCII with no space or IRI-reserved delimiter
/// (`"<>{}|\^` and the backtick), start with a scheme and end in `#`, `/` or `:`, so the
/// content-id note's last-delimiter rule (GitHub #470) strips exactly the namespace.
///
/// The scheme is the engine's absolute-IRI rule read on the namespace (issue #677): everything
/// before the first `:` is a letter, then letters, digits, `+`, `-` or `.` (RFC 3986 §3.1). An
/// IRI the emitter writes is the namespace followed by a non-empty sequence name, so with such a
/// scheme every IRI is absolute; without one (`#`, `/`, `:`, `_:`, `S231#`, `a#b/`) every IRI is
/// relative, a blank node or a compact IRI, and the engine refuses the document.
///
/// The scheme must not be `S231` either, the prefix the emitted context binds. Under `S231:` or
/// `S231:x/` every IRI written is a compact IRI the engine expands into the vocabulary's
/// namespace (`http://data.ashrae.org/S231#…`), so the document loads but its IRIs no longer
/// start with the namespace stage 2 maps them back by. `S231://x/` is refused with them although
/// it is no compact IRI: JSON-LD (and the engine) never splits a token whose suffix begins with
/// `//`, so its IRIs are absolute and the document loads as written. The rule refuses the scheme
/// whole on purpose: an author who writes `S231://` means nothing a namespace needs, and a
/// document whose every node reads like a term of the S231 vocabulary misleads a reader who does
/// not know that exemption.
pub(crate) fn namespace_problem(namespace: &str) -> Option<&'static str> {
    if namespace.is_empty() {
        return Some("is empty");
    }
    if namespace.len() > MAX_NAMESPACE_BYTES {
        return Some("is longer than 256 bytes");
    }
    if namespace
        .bytes()
        .any(|b| !(0x21..=0x7e).contains(&b) || b"\"<>{}|\\^`".contains(&b))
    {
        return Some("contains a character outside printable ASCII or an IRI-reserved one");
    }
    let Some((scheme, _)) = namespace.split_once(':') else {
        return Some("has no scheme: an absolute IRI starts with one and a `:`");
    };
    if !is_scheme(scheme) {
        return Some(
            "has no scheme: before its first `:` must be a letter, then letters, digits, `+`, \
             `-` or `.`",
        );
    }
    if scheme == S231_PREFIX {
        return Some(
            "has the scheme `S231`, the prefix the document's context binds; refused whole, as \
             `S231:x` is a compact IRI in the S231 vocabulary",
        );
    }
    if !namespace.ends_with(['#', '/', ':']) {
        return Some("does not end in `#`, `/` or `:`");
    }
    None
}

/// Whether `text` is an RFC 3986 scheme: a letter, then letters, digits, `+`, `-` or `.`.
fn is_scheme(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

/// The IRIs of one emitted sequence.
#[derive(Clone, Debug)]
pub(crate) struct Scheme {
    root: String,
    prefix: String,
}

impl Scheme {
    /// The scheme for `sequence` under `namespace`.
    pub(crate) fn new(namespace: &str, qualifier: &str, sequence: &str) -> Self {
        let root = if qualifier.is_empty() {
            format!("{namespace}{sequence}")
        } else {
            format!("{namespace}{qualifier}.{sequence}")
        };
        let prefix = format!("{root}.");
        Self { root, prefix }
    }

    /// The root (sequence) IRI.
    pub(crate) fn root(&self) -> &str {
        &self.root
    }

    /// The IRI of a declared name or a `block.member` path.
    pub(crate) fn local(&self, path: &str) -> String {
        format!("{}{path}", self.prefix)
    }

    /// The IRI of `block.member`.
    pub(crate) fn member(&self, block: &str, member: &str) -> String {
        format!("{}{block}.{member}", self.prefix)
    }

    /// The model path an IRI names: `Some("")` for the root, `Some(path)` under the root prefix,
    /// `None` for anything else.
    pub(crate) fn model_path<'a>(&self, iri: &'a str) -> Option<&'a str> {
        if iri == self.root {
            return Some("");
        }
        iri.strip_prefix(self.prefix.as_str())
            .filter(|path| !path.is_empty())
    }
}

/// The class IRI of a catalog class path.
pub(crate) fn class_iri(class_path: &str) -> String {
    format!("{CLASS_BASE}{class_path}")
}
