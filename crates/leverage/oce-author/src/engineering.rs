//! Engineering settings use the facade codec on every route. No inferred fields.
use crate::{Dir, IoFaultKind, Sequence};
use oce_api::engineering::{IoBudget, IoError};

/// Author refusal envelope. [`IoFault::code`] identifies the specific codec failure.
pub const IO_SETTINGS: &str = "io-settings";

/// Bounded location and category, without the authored payload.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct IoFault {
    /// Expanded subject, or document/structural path before identity resolution.
    pub subject: String,
    /// Shared codec category.
    pub kind: IoFaultKind,
    /// Failed setting or budget.
    pub field: &'static str,
}

impl IoFault {
    pub(crate) fn new(subject: &str, e: IoError) -> Self {
        Self {
            subject: oce_api::quoted_identifier(subject),
            kind: e.kind,
            field: e.field,
        }
    }

    pub(crate) fn at(subject: &str, kind: IoFaultKind, field: &'static str) -> Self {
        Self::new(subject, IoError::new(kind, field))
    }

    /// The same stable diagnostic spelling as the engine.
    #[must_use]
    pub fn code(&self) -> &'static str {
        use oce_api::DiagCode::*;
        match self.kind {
            IoFaultKind::Placement => IoPlacement,
            IoFaultKind::Duplicate => IoDuplicate,
            IoFaultKind::Shape => IoShape,
            IoFaultKind::Value => IoValue,
            IoFaultKind::Conflict => IoConflict,
            IoFaultKind::Limit => IoLimit,
            // `oce-cli`'s `public_errors_and_reports` test holds that every fault is named above.
            _ => IoValue,
        }
        .as_str()
    }
}

impl std::fmt::Display for IoFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} on {} at field {}",
            self.code(),
            self.subject,
            self.field
        )
    }
}

impl Sequence {
    pub(crate) fn io_subject(&self, name: Option<&str>) -> String {
        let mut root = format!("{}{}", self.namespace(), self.qualified_name());
        if let Some(name) = name {
            root.push('.');
            root.push_str(name);
        }
        root
    }

    pub(crate) fn root_json(&self, budget: &mut IoBudget) -> Result<Option<String>, IoFault> {
        self.io
            .as_ref()
            .map(|s| budget.encode_root(s))
            .transpose()
            .map_err(|e| IoFault::new(&self.io_subject(None), e))
    }
}

impl crate::Boundary {
    pub(crate) fn io_json(
        &self,
        dir: Dir,
        budget: &mut IoBudget,
    ) -> Result<Option<String>, IoError> {
        self.io.map(|s| budget.encode_port(s, dir)).transpose()
    }
}
