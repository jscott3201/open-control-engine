//! Source identities and evidence. Never part of an execution artifact.
use crate::{ConnectorId, Dir, ValueType};
use alloc::{collections::BTreeMap, string::String, sync::Arc, vec::Vec};

/// Expanded identities captured before boundary elision.
#[derive(Clone, Debug)]
pub struct Interface {
    /// Root-only engineering request; absent means no profile was supplied.
    pub io: Option<RootSettings>,
    /// Expanded root node.
    pub root: Arc<str>,
    /// Inputs then outputs, each sorted by expanded IRI.
    pub declarations: Vec<Declaration>,
    /// Original child port identity by surviving connector, excluding lowering wires.
    pub endpoints: Vec<Option<Endpoint>>,
}

/// Identity of a child port in the bound block signature.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Endpoint {
    /// Expanded child port.
    pub iri: Arc<str>,
    /// Expanded owning instance.
    pub owner: Arc<str>,
    /// Role within the block.
    pub direction: Dir,
    /// Zero-based port position within this direction.
    pub port: usize,
}

/// One root subject, independent of whether it has an executable key.
#[derive(Clone, Debug)]
pub struct Declaration {
    /// Explicit settings on this subject only, never inherited from a driver.
    pub io: Option<PortSettings>,
    /// Input or output on the root.
    pub direction: Dir,
    /// Expanded subject.
    pub iri: Arc<str>,
    /// Native type, not inferred from semantic evidence.
    pub value_type: ValueType,
    /// All target inputs or the output driver, including lowered wires.
    pub links: Vec<ConnectorId>,
    /// Source records, in order, including repetitions.
    pub records: Vec<SemanticRecord>,
    /// Derived once; never an emission source.
    pub projection: Projection,
}

/// Engineering list request, preserving omission separately from false.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RootSettings {
    /// Select all executable root declarations when explicitly true.
    pub generate_pointlist: Option<bool>,
    /// Printed label only, never a filter or an installation claim.
    pub controlled_device: Option<String>,
}

/// Explicit physical classification. Absence means unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Physical {
    /// Input sensor.
    Sensor,
    /// Output actuator.
    Actuator,
    /// Software signal of either direction.
    Software,
}

/// Trend request; the host owns sampling.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TrendRequest {
    /// Zero means on change, positive means periodic in seconds.
    pub interval: f64,
    /// Absent means enabled within a present trend.
    pub enable: Option<bool>,
}

/// Sampling cadence requested by a checked declaration. The host owns scheduling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrendCadence {
    /// Sample on a change in value.
    OnChange,
    /// Positive interval in seconds, including fractional seconds.
    Periodic(f64),
}

impl TrendRequest {
    /// Interpret the interval without discarding it when disabled.
    #[must_use]
    pub fn cadence(self) -> TrendCadence {
        if self.interval == 0.0 {
            TrendCadence::OnChange
        } else {
            TrendCadence::Periodic(self.interval)
        }
    }

    /// Omission enables a present request. `enable` retains explicitness.
    #[must_use]
    pub fn enabled(self) -> bool {
        self.enable.unwrap_or(true)
    }
}

/// Explicit declaration fields. No inferred medium or actual wiring.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PortSettings {
    /// Unknown when omitted.
    pub physical: Option<Physical>,
    /// Requested wiring, default false.
    pub hardwired: Option<bool>,
    /// Unspecified when omitted.
    pub trend: Option<TrendRequest>,
}

impl PortSettings {
    /// Requested connection, defaulting to false. Never evidence of installation.
    #[must_use]
    pub fn requests_hardwiring(self) -> bool {
        self.hardwired.unwrap_or(false)
    }
}

/// Exact decoded text of one project metadata tuple.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SemanticRecord {
    /// Case-sensitive language.
    pub language: String,
    /// Version spelling, not a number.
    pub version: String,
    /// MIME type without parameters.
    pub format: String,
    /// Unnormalized UTF-8.
    pub payload: String,
}

/// Only the known project profile contributes facts. Unit comparability is unchecked.
pub type Projection = BTreeMap<&'static str, Evidence>;

/// Resolution of one independent claim.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evidence {
    /// Every contributing source in record order.
    pub sources: Vec<Source>,
    /// Index in `sources` of a confirmed representative, absent on confirmed conflict.
    pub effective: Option<usize>,
    /// Confirmed sources disagree.
    pub conflict: bool,
    /// A provisional or unspecified source disagrees with another source.
    pub tentative_disagreement: bool,
}

/// An indexed source claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// Zero-based index including opaque records.
    pub ordinal: usize,
    /// Only explicit false confirms the claim.
    pub provisional: Option<bool>,
    /// Exact decoded value.
    pub claim: Claim,
}

/// Atomic values compared as a whole; nothing here authorizes a binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// A name, label, source unit or absolute IRI.
    Text(String),
    /// Ordered tags.
    Tags(Vec<String>),
    /// Component class and relationship.
    Component(String, String),
    /// Local role name and pairing instructions.
    Role(String, String),
    /// Site or space.
    Scope(String),
    /// Function IRI and nonempty ordered input classes.
    Function(String, Vec<String>),
    /// Host computation and ordered input classes, possibly empty.
    Computation(String, Vec<String>),
    /// Complete 223 source pattern.
    Pattern(Box<Pattern>),
}

use alloc::boxed::Box;

/// Source terms, not verified vocabulary equivalences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// Source pattern.
    pub pattern: String,
    /// Property class.
    pub property_class: String,
    /// Quantity kind if available.
    pub quantitykind: Option<String>,
    /// Unit if available.
    pub unit: Option<String>,
    /// Medium if available.
    pub medium: Option<String>,
    /// Ordered aspects.
    pub aspects: Vec<String>,
    /// Missing, explicit null, or a source term.
    pub enumerationkind: Option<Option<String>>,
}
