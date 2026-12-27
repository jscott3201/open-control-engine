//! The emitter: one deterministic path from the authoring model to flat CXF (authoring note,
//! "Emitter"; decisions 2, 3, 6, 10, 15, 16, 17 and 21).
//!
//! [`emit`] runs stage 1 ([`crate::validate_author_side`]) first and refuses with
//! [`EmitError::Invalid`] on any error finding, so it never writes a document it knows to be
//! wrong. It then writes one flat, single-root document in the fixed layout of
//! [`writer`](self): authored order everywhere, never sorted; instance IRIs
//! `{root}.{local}` with the sequence's local qualifier retained; block classes under the fixed class base; only the
//! assignments the author wrote; boundary `unit`, `quantity` and `displayUnit` and ordered semantic
//! records. The bytes are checked against [`oce_api::MAX_CXF_BYTES`] before they are returned.
//! Emitting one model twice yields identical bytes; text-form annotations and suffixes never
//! reach the output.

pub(crate) mod iri;
mod params;
mod writer;

use std::fmt;

use oce_api::{ClassPorts, MAX_CXF_BYTES};

use crate::model::Sequence;
use crate::validate::{Finding, Severity, author_side_with_ports};

pub(crate) use iri::Scheme;
use iri::namespace_problem;
pub use iri::{CLASS_BASE, DEFAULT_NAMESPACE, MAX_NAMESPACE_BYTES, TRANSLATION_SOFTWARE_VERSION};

/// How to emit: today, the instance namespace.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmitOptions {
    /// Explicit instance namespace. `None` preserves an imported root and uses
    /// [`DEFAULT_NAMESPACE`] on fresh models. Use [`Sequence::rebase`] to move an import.
    pub namespace: Option<String>,
}

impl EmitOptions {
    pub(crate) fn resolve<'a>(&'a self, sequence: &'a Sequence) -> Result<&'a str, EmitError> {
        let namespace = self
            .namespace
            .as_deref()
            .unwrap_or_else(|| sequence.namespace());
        let problem = namespace_problem(namespace).or_else(|| {
            (sequence.origin_root.is_some() && namespace != sequence.namespace())
                .then_some("conflicts with origin; explicitly rebase first")
        });
        if let Some(problem) = problem {
            return Err(EmitError::InvalidNamespace {
                namespace: namespace.into(),
                problem,
            });
        }
        Ok(namespace)
    }

    /// Preserve an imported namespace or use [`DEFAULT_NAMESPACE`] for a fresh model.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// These options with the instance namespace replaced. Never derive a namespace from a host
    /// path or a UUID-shaped value (decision 6); [`emit`] checks the spelling.
    #[must_use]
    pub fn with_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }
}

/// Why [`emit`] wrote nothing. Never a panic.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmitError {
    /// Stage 1 or the target writer refused the model. Carries the original author findings.
    #[non_exhaustive]
    Invalid {
        /// The findings, in the order of the model.
        findings: Vec<Finding>,
    },
    /// The namespace in [`EmitOptions`] is malformed.
    #[non_exhaustive]
    InvalidNamespace {
        /// The namespace as given.
        namespace: String,
        /// What is wrong with it.
        problem: &'static str,
    },
    /// The document is larger than [`oce_api::MAX_CXF_BYTES`], which every engine refuses.
    #[non_exhaustive]
    TooLarge {
        /// The document size in bytes.
        bytes: usize,
        /// The limit.
        limit: usize,
    },
}

impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { findings } => {
                write!(f, "the sequence has {} error finding(s)", findings.len())?;
                if let Some(first) = findings.first() {
                    write!(f, "; first: {first}")?;
                }
                Ok(())
            }
            Self::InvalidNamespace { namespace, problem } => {
                write!(f, "namespace `{namespace}` {problem}")
            }
            Self::TooLarge { bytes, limit } => {
                write!(
                    f,
                    "the document is {bytes} bytes; an engine loads at most {limit}"
                )
            }
        }
    }
}

impl std::error::Error for EmitError {}

/// Emit `sequence` as flat CXF bytes after stage-1 validation.
///
/// The root node carries the translation-software label, `S231:translationSoftware`
/// (`open-control-engine`) and `S231:translationSoftwareVersion` (this crate's version, the
/// workspace version), so the bytes of one sequence differ between versions. The canonical
/// content id an engine mints for the loaded document does not: no importer reads the label back.
///
/// # Errors
///
/// [`EmitError::Invalid`] when stage 1 finds an error, [`EmitError::InvalidNamespace`] for a
/// malformed namespace and [`EmitError::TooLarge`] for a document above
/// [`oce_api::MAX_CXF_BYTES`]. Never panics.
pub fn emit(sequence: &Sequence, options: &EmitOptions) -> Result<Vec<u8>, EmitError> {
    let namespace = options.resolve(sequence)?;
    let (findings, ports) = author_side_with_ports(sequence, namespace);
    if findings.iter().any(|f| f.severity == Severity::Error) {
        return Err(EmitError::Invalid { findings });
    }
    write(sequence, namespace, &ports)
}

/// Write the document from already-resolved ports and check its size.
pub(crate) fn write(
    sequence: &Sequence,
    namespace: &str,
    ports: &[Option<ClassPorts>],
) -> Result<Vec<u8>, EmitError> {
    let scheme = Scheme::new(namespace, &sequence.qualified_name());
    let bytes = writer::document(sequence, &scheme, ports)?.into_bytes();
    check_size(bytes.len())?;
    Ok(bytes)
}

/// Refuse a document above [`MAX_CXF_BYTES`].
pub(crate) fn check_size(bytes: usize) -> Result<(), EmitError> {
    if bytes > MAX_CXF_BYTES {
        return Err(EmitError::TooLarge {
            bytes,
            limit: MAX_CXF_BYTES,
        });
    }
    Ok(())
}

/// Emit with stage 1 bypassed — the parity test's path (authoring note, "Finding codes"). Ports
/// come from stage 1 where it resolved them, else from the class defaults, else from the
/// catalog's named default ports, so a defect stage 1 would refuse reaches the engine with the
/// block's interface intact and the engine judges the defect itself. A sequence budget refusal
/// leaves no complete probe list to repair and cannot be bypassed. Never part of the public API.
#[cfg(test)]
pub(crate) fn emit_unchecked(
    sequence: &Sequence,
    options: &EmitOptions,
) -> Result<Vec<u8>, EmitError> {
    let namespace = options.resolve(sequence)?;
    let (findings, mut ports) = author_side_with_ports(sequence, namespace);
    if ports.len() != sequence.blocks.len() {
        return Err(EmitError::Invalid { findings });
    }
    for (block, slot) in sequence.blocks.iter().zip(ports.iter_mut()) {
        if slot.is_none() {
            *slot = oce_api::class_ports(&block.class_path, &[])
                .ok()
                .or_else(|| named_default_ports(&block.class_path));
        }
    }
    write(sequence, namespace, &ports)
}

/// The catalog's default ports of a class whose ports are all named.
#[cfg(test)]
fn named_default_ports(class_path: &str) -> Option<ClassPorts> {
    let entry = oce_api::catalog()
        .iter()
        .find(|e| e.class_path == class_path)?;
    // Start from a resolved scalar interface: the table under test may be missing
    // required parameters even at its defaults (e.g. Hysteresis.uLow and uHigh).
    let mut fixture = oce_api::class_ports("CDL.Reals.Abs", &[]).expect("Abs resolves by default");
    let scalar = fixture.inputs.pop().expect("Abs has a scalar input");
    let side = |ports: &[oce_api::CatalogPort]| -> Option<Vec<oce_api::ClassPort>> {
        ports
            .iter()
            .map(|p| {
                let name = p.name?;
                let mut port = scalar.clone();
                port.name = name.to_owned();
                port.connector = name;
                port.kind = p.kind;
                Some(port)
            })
            .collect()
    };
    fixture.class_path = entry.class_path;
    fixture.inputs = side(&entry.inputs)?;
    fixture.outputs = side(&entry.outputs)?;
    Some(fixture)
}
