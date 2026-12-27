//! Imported identity and the one explicit operation that changes it.
use std::collections::{BTreeMap, BTreeSet};

use oce_api::semantic::{Fault, RecordBudget, RecordError};

use crate::emit::iri::namespace_problem;
use crate::validate::Anchor;
use crate::{Boundary, DEFAULT_NAMESPACE, Dir, OriginSubject, SemanticRecord, Sequence};

/// A facade codec failure with its expanded boundary identity. Never includes payload text.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordFault {
    /// Expanded declaration IRI.
    pub subject: String,
    /// Codec failure category.
    pub kind: Fault,
    /// Zero-based source record index.
    pub ordinal: usize,
    /// Failed field or budget.
    pub field: &'static str,
}

impl RecordFault {
    pub(crate) fn new(subject: String, e: RecordError) -> Self {
        Self {
            subject,
            kind: e.kind,
            ordinal: e.ordinal,
            field: e.field,
        }
    }
}

impl std::fmt::Display for RecordFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "semantic-records {:?} on {} at record {}, field {}",
            self.kind,
            oce_api::quoted_identifier(&self.subject),
            self.ordinal,
            self.field
        )
    }
}

/// Why an identity or its attached evidence cannot be preserved.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EvidenceError {
    /// Invalid provenance, model or acknowledgement.
    #[non_exhaustive]
    Invalid {
        /// What is wrong, for a person to read.
        problem: String,
    },
    /// A record failed the shared codec.
    #[non_exhaustive]
    Record {
        /// The record and what is wrong with it.
        source: RecordFault,
    },
    /// Engineering settings failed the shared codec.
    #[non_exhaustive]
    Io {
        /// The settings and what is wrong with them.
        source: crate::IoFault,
    },
}

impl From<&str> for EvidenceError {
    fn from(reason: &str) -> Self {
        Self::Invalid {
            problem: reason.to_owned(),
        }
    }
}

impl std::fmt::Display for EvidenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid { problem } => f.write_str(problem),
            Self::Record { source } => source.fmt(f),
            Self::Io { source } => source.fmt(f),
        }
    }
}

impl std::error::Error for EvidenceError {}

impl Sequence {
    pub(crate) fn namespace(&self) -> &str {
        self.origin_root
            .as_deref()
            .and_then(|r| r.rfind(['#', '/', ':']).map(|i| &r[..=i]))
            .unwrap_or(DEFAULT_NAMESPACE)
    }

    pub(crate) fn check_subject(
        &self,
        b: &Boundary,
        direction: Dir,
        budget: &mut RecordBudget,
        io: &mut oce_api::engineering::IoBudget,
    ) -> Result<(), EvidenceError> {
        if let Some(origin) = &b.origin_subject {
            let root = self
                .origin_root
                .as_ref()
                .ok_or("subject without originRoot")?;
            if origin.direction != direction
                || origin.iri.len() > 512
                || origin.iri != format!("{root}.{}", b.name)
            {
                return Err("stale or mismatched originSubject".into());
            }
        }
        b.io_json(direction, io).map_err(|e| EvidenceError::Io {
            source: crate::IoFault::new(&self.io_subject(Some(b.name.as_str())), e),
        })?;
        budget.check(&b.records).map_err(|e| {
            let iri = format!("{}{}.{}", self.namespace(), self.qualified_name(), b.name);
            EvidenceError::Record {
                source: RecordFault::new(iri, e),
            }
        })?;
        Ok(())
    }

    pub(crate) fn check_evidence(&self) -> Result<(), (Anchor, String, EvidenceError)> {
        if let Some(root) = &self.origin_root {
            let ns = self.namespace();
            if root.len() > 512
                || namespace_problem(ns).is_some()
                || root.strip_prefix(ns) != Some(self.qualified_name().as_str())
                || !crate::identifier::valid_root_prefix(&self.root_prefix)
                || crate::Identifier::new(self.name.as_str()).is_err()
            {
                return Err((
                    Anchor::Sequence,
                    "sequence".into(),
                    "invalid or stale originRoot".into(),
                ));
            }
        }
        let mut budget = RecordBudget::default();
        let mut io = oce_api::engineering::IoBudget::default();
        self.root_json(&mut io).map_err(|e| {
            (
                Anchor::Sequence,
                "sequence".into(),
                EvidenceError::Io { source: e },
            )
        })?;
        let mut seen = BTreeSet::new();
        for (direction, list) in [(Dir::In, &self.inputs), (Dir::Out, &self.outputs)] {
            for (index, b) in list.iter().enumerate() {
                let anchor = match direction {
                    Dir::In => Anchor::Input(index),
                    Dir::Out => Anchor::Output(index),
                };
                if self.origin_root.is_some()
                    && (!seen.insert(b.name.as_str())
                        || crate::Identifier::new(b.name.as_str()).is_err())
                {
                    return Err((
                        anchor,
                        b.name.to_string(),
                        "invalid or duplicate subject".into(),
                    ));
                }
                self.check_subject(b, direction, &mut budget, &mut io)
                    .map_err(|problem| (anchor, b.name.to_string(), problem))?;
            }
        }
        Ok(())
    }

    /// Rebase every declaration onto `namespace`, returning the old-to-new subject map.
    /// The callback must acknowledge each unchanged payload by old subject and ordinal.
    /// This invalidates prior binding evidence. Opaque references are never rewritten.
    /// # Errors
    /// Invalid identities, invalid models and declined acknowledgements leave `self` intact.
    pub fn rebase(
        &mut self,
        namespace: &str,
        mut acknowledge: impl FnMut(&str, usize, &SemanticRecord) -> bool,
    ) -> Result<BTreeMap<String, String>, EvidenceError> {
        if let Some(problem) = namespace_problem(namespace) {
            return Err(problem.into());
        }
        self.check_evidence().map_err(|(_, _, why)| why)?;
        let old = format!("{}{}", self.namespace(), self.qualified_name());
        let root = format!("{namespace}{}", self.qualified_name());
        let mut next = self.clone();
        next.origin_root = Some(root.clone());
        let mut map = BTreeMap::new();
        for (direction, list) in [(Dir::In, &mut next.inputs), (Dir::Out, &mut next.outputs)] {
            for b in list {
                let iri = format!("{root}.{}", b.name);
                map.insert(format!("{old}.{}", b.name), iri.clone());
                b.origin_subject = Some(OriginSubject { direction, iri });
            }
        }
        if let Some(f) = crate::validate_author_side(&next)
            .into_iter()
            .find(|f| f.severity == crate::Severity::Error)
        {
            return Err(EvidenceError::Invalid { problem: f.detail });
        }
        for b in self.inputs.iter().chain(&self.outputs) {
            let iri = format!("{old}.{}", b.name);
            for (i, r) in b.records.iter().enumerate() {
                if !acknowledge(&iri, i, r) {
                    return Err(EvidenceError::Invalid {
                        problem: format!("unacknowledged {iri} record {i}"),
                    });
                }
            }
        }
        *self = next;
        Ok(map)
    }
}
