//! A typed builder over the model.
//!
//! The builder refuses, with a typed [`BuildError`], every defect it can see without the catalog:
//! a malformed or duplicate name, a malformed provenance id or semantic field, a non-finite
//! boundary bound, an assignment to a
//! block not yet declared, a reference to a sequence parameter not yet declared, an array element
//! index the template does not take, and a malformed connection endpoint. What needs the catalog
//! (classes, parameters, kinds, rules, ports) is [`crate::validate()`]'s.

use std::fmt;

use crate::identifier::{
    Identifier, IdentifierError, ProvenanceId, ProvenanceIdError, check_identifier_syntax,
};
#[cfg(doc)]
use crate::model::SignalType;
use crate::model::{
    Assignment, Block, Bound, Boundary, Connection, Endpoint, Literal, ParamValue, ParameterType,
    Sequence, SequenceParameter,
};
use crate::validate::boundary_syntax_problems;

/// Why the builder refused a step.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildError {
    /// The local qualifier is not a bounded list of dot-separated identifiers.
    InvalidRootPrefix,
    /// A declared name is not a valid identifier.
    #[non_exhaustive]
    InvalidName {
        /// The name as given.
        name: String,
        /// The rule it breaks.
        error: IdentifierError,
    },
    /// A name is already declared as a parameter, input, output or block.
    #[non_exhaustive]
    DuplicateName {
        /// The name.
        name: String,
    },
    /// The provenance id is malformed.
    #[non_exhaustive]
    InvalidProvenanceId {
        /// The id as given.
        id: String,
        /// The rule it breaks.
        error: ProvenanceIdError,
    },
    /// A boundary record failed the shared codec.
    #[non_exhaustive]
    Record {
        /// The record and what is wrong with it.
        source: crate::RecordFault,
    },
    /// Invalid or repeated engineering settings.
    #[non_exhaustive]
    Io {
        /// The settings and what is wrong with them.
        source: crate::IoFault,
    },
    /// A boundary's semantic slot, `quantity` or `display_unit` is malformed.
    #[non_exhaustive]
    InvalidSemanticPoint {
        /// The boundary name.
        name: String,
        /// The first problem.
        problem: String,
    },
    /// An assignment names a block not yet declared.
    #[non_exhaustive]
    UnknownBlock {
        /// The block name as given.
        block: String,
    },
    /// A reference names a sequence parameter not yet declared.
    #[non_exhaustive]
    UnknownReference {
        /// The referenced name as given.
        name: String,
    },
    /// An assigned parameter name is not an identifier.
    #[non_exhaustive]
    InvalidParameterName {
        /// The name as given.
        name: String,
        /// The rule it breaks.
        error: IdentifierError,
    },
    /// An array element's indices do not fit the template's rank, or one is zero.
    #[non_exhaustive]
    InvalidElementIndex {
        /// The template as given.
        template: String,
        /// The indices as given.
        indices: Vec<usize>,
    },
    /// A connection endpoint is not `name` or `block.port` with identifier parts.
    #[non_exhaustive]
    MalformedEndpoint {
        /// The endpoint as given.
        spelling: String,
    },
    /// A boundary bound is NaN or infinite (the engine's `non-finite-bound`; issue #492).
    #[non_exhaustive]
    NonFiniteBound {
        /// The boundary name.
        name: String,
        /// `min` or `max`.
        side: &'static str,
    },
}

impl BuildError {
    fn evidence(name: String, problem: crate::EvidenceError) -> Self {
        match problem {
            crate::EvidenceError::Record { source } => Self::Record { source },
            crate::EvidenceError::Io { source } => Self::Io { source },
            crate::EvidenceError::Invalid { detail } => Self::InvalidSemanticPoint {
                name,
                problem: detail,
            },
        }
    }
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record { source } => source.fmt(f),
            Self::Io { source } => source.fmt(f),
            Self::InvalidRootPrefix => write!(f, "invalid local root qualifier"),
            Self::InvalidName { name, error } => write!(f, "name `{name}`: {error}"),
            Self::DuplicateName { name } => write!(f, "name `{name}` is already declared"),
            Self::InvalidProvenanceId { id, error } => write!(f, "provenance id `{id}`: {error}"),
            Self::InvalidSemanticPoint { name, problem } => {
                write!(f, "boundary `{name}`: {problem}")
            }
            Self::UnknownBlock { block } => write!(f, "block `{block}` is not declared"),
            Self::UnknownReference { name } => {
                write!(f, "sequence parameter `{name}` is not declared")
            }
            Self::InvalidParameterName { name, error } => {
                write!(f, "parameter name `{name}`: {error}")
            }
            Self::InvalidElementIndex { template, indices } => {
                write!(
                    f,
                    "indices {indices:?} do not fit the template `{template}`"
                )
            }
            Self::MalformedEndpoint { spelling } => {
                write!(f, "endpoint `{spelling}` is not `name` or `block.port`")
            }
            Self::NonFiniteBound { name, side } => {
                write!(
                    f,
                    "non-finite-bound: `{side}` of boundary `{name}` is not finite"
                )
            }
        }
    }
}

impl std::error::Error for BuildError {}

/// Builds a [`Sequence`] one checked step at a time, in authored order.
///
/// ```
/// use oce_author::{Boundary, Identifier, Literal, SequenceBuilder, SignalType, validate};
///
/// let sequence = SequenceBuilder::new("econ_enable")?
///     .parameter("dTHys", SignalType::Real, Literal::Integer(1))?
///     .input(Boundary::new(Identifier::new("TOut")?, SignalType::Real))?
///     .input(Boundary::new(Identifier::new("TOutCut")?, SignalType::Real))?
///     .output(Boundary::new(Identifier::new("ecoEna")?, SignalType::Boolean))?
///     .block("sub", "CDL.Reals.Subtract")?
///     .block("hys", "CDL.Reals.Hysteresis")?
///     .assign("hys", "uLow", Literal::Real(0.0))?
///     .assign_ref("hys", "uHigh", "dTHys")?
///     .connect("TOutCut", "sub.u1")?
///     .connect("TOut", "sub.u2")?
///     .connect("sub.y", "hys.u")?
///     .connect("hys.y", "ecoEna")?
///     .build();
/// assert!(validate(&sequence).is_empty());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct SequenceBuilder {
    sequence: Sequence,
    budget: oce_api::semantic::RecordBudget,
    io: oce_api::engineering::IoBudget,
}

fn declared(name: &str) -> Result<Identifier, BuildError> {
    Identifier::new(name).map_err(|error| BuildError::InvalidName {
        name: name.to_owned(),
        error,
    })
}

impl SequenceBuilder {
    /// Start a sequence named `name`.
    ///
    /// # Errors
    ///
    /// [`BuildError::InvalidName`].
    pub fn new(name: &str) -> Result<Self, BuildError> {
        Ok(Self {
            sequence: Sequence::new(declared(name)?),
            budget: Default::default(),
            io: Default::default(),
        })
    }

    fn is_declared(&self, name: &str) -> bool {
        let s = &self.sequence;
        s.params.iter().any(|p| p.name.as_str() == name)
            || s.inputs.iter().any(|b| b.name.as_str() == name)
            || s.outputs.iter().any(|b| b.name.as_str() == name)
            || s.blocks.iter().any(|b| b.name.as_str() == name)
    }

    fn fresh(&self, name: &str) -> Result<Identifier, BuildError> {
        let id = declared(name)?;
        if self.is_declared(name) {
            return Err(BuildError::DuplicateName {
                name: name.to_owned(),
            });
        }
        Ok(id)
    }

    /// Set the provenance id this sequence derives from ([`crate::Sequence::derived_from`]).
    ///
    /// # Errors
    ///
    /// [`BuildError::InvalidProvenanceId`].
    pub fn derived_from(mut self, id: &str) -> Result<Self, BuildError> {
        let id = ProvenanceId::new(id).map_err(|error| BuildError::InvalidProvenanceId {
            id: id.to_owned(),
            error,
        })?;
        self.sequence.derived_from = Some(id);
        Ok(self)
    }

    /// Set explicit root engineering requests once. Set `Boundary::io` before adding a port.
    /// # Errors
    /// Invalid, repeated or over-budget settings return [`BuildError::Io`].
    pub fn io(mut self, settings: crate::RootSettings) -> Result<Self, BuildError> {
        if self.sequence.io.is_some() {
            return Err(BuildError::Io {
                source: crate::IoFault::at(
                    &self.sequence.io_subject(None),
                    crate::IoFaultKind::Duplicate,
                    "io",
                ),
            });
        }
        self.sequence.io = Some(settings);
        self.sequence
            .root_json(&mut self.io)
            .map_err(|source| BuildError::Io { source })?;
        Ok(self)
    }

    /// Set an expanded origin after choosing the local qualifier, before adding subjects.
    /// # Errors
    /// Refuses a stale, conflicting or malformed identity.
    pub fn origin_root(mut self, root: &str) -> Result<Self, BuildError> {
        self.sequence.origin_root = Some(root.to_owned());
        self.sequence
            .check_evidence()
            .map_err(|(_, name, problem)| BuildError::evidence(name, problem))?;
        Ok(self)
    }

    /// Keep a local qualifier between the namespace and sequence name.
    ///
    /// # Errors
    /// [`BuildError::InvalidRootPrefix`] for an invalid qualifier.
    pub fn root_prefix(mut self, prefix: &str) -> Result<Self, BuildError> {
        if !crate::identifier::valid_root_prefix(prefix) {
            return Err(BuildError::InvalidRootPrefix);
        }
        self.sequence.root_prefix = prefix.to_owned();
        if self.sequence.origin_root.is_some() {
            self.sequence
                .check_evidence()
                .map_err(|_| BuildError::InvalidRootPrefix)?;
        }
        Ok(self)
    }

    /// Declare a sequence parameter of a [`SignalType`] or a [`ParameterType`] (an enumeration
    /// type name). Whether the type is known and the literal fits it is the validator's
    /// (`unknown-enum-type`, `parameter-kind-mismatch`, `unknown-enum-literal`), as is finiteness.
    ///
    /// # Errors
    ///
    /// [`BuildError::InvalidName`] or [`BuildError::DuplicateName`].
    pub fn parameter(
        mut self,
        name: &str,
        value_type: impl Into<ParameterType>,
        value: Literal,
    ) -> Result<Self, BuildError> {
        let name = self.fresh(name)?;
        self.sequence
            .params
            .push(SequenceParameter::new(name, value_type, value));
        Ok(self)
    }

    fn boundary(&mut self, boundary: &Boundary, direction: crate::Dir) -> Result<(), BuildError> {
        self.fresh(boundary.name.as_str())?;
        self.sequence
            .check_subject(boundary, direction, &mut self.budget, &mut self.io)
            .map_err(|problem| BuildError::evidence(boundary.name.to_string(), problem))?;
        if let Some(problem) = boundary_syntax_problems(boundary).into_iter().next() {
            return Err(BuildError::InvalidSemanticPoint {
                name: boundary.name.as_str().to_owned(),
                problem,
            });
        }
        for (side, bound) in [("min", boundary.min), ("max", boundary.max)] {
            if let Some(Bound::Real(value)) = bound
                && !value.is_finite()
            {
                return Err(BuildError::NonFiniteBound {
                    name: boundary.name.as_str().to_owned(),
                    side,
                });
            }
        }
        Ok(())
    }

    /// Declare a boundary input.
    ///
    /// # Errors
    ///
    /// [`BuildError::InvalidName`], [`BuildError::DuplicateName`],
    /// [`BuildError::InvalidSemanticPoint`] or [`BuildError::NonFiniteBound`].
    pub fn input(mut self, boundary: Boundary) -> Result<Self, BuildError> {
        self.boundary(&boundary, crate::Dir::In)?;
        self.sequence.inputs.push(boundary);
        Ok(self)
    }

    /// Declare a boundary output.
    ///
    /// # Errors
    ///
    /// As [`SequenceBuilder::input`].
    pub fn output(mut self, boundary: Boundary) -> Result<Self, BuildError> {
        self.boundary(&boundary, crate::Dir::Out)?;
        self.sequence.outputs.push(boundary);
        Ok(self)
    }

    /// Declare a block of catalog class `class_path`. The class is checked by the validator.
    ///
    /// # Errors
    ///
    /// [`BuildError::InvalidName`] or [`BuildError::DuplicateName`].
    pub fn block(mut self, name: &str, class_path: &str) -> Result<Self, BuildError> {
        let name = self.fresh(name)?;
        self.sequence.blocks.push(Block::new(name, class_path));
        Ok(self)
    }

    /// Declare a conditional leaf. Stage 1 checks the expression against the complete sequence.
    ///
    /// # Errors
    /// [`BuildError::InvalidName`] or [`BuildError::DuplicateName`].
    pub fn guarded_block(
        mut self,
        name: &str,
        class_path: &str,
        guard: &str,
    ) -> Result<Self, BuildError> {
        let mut block = Block::new(self.fresh(name)?, class_path);
        block.guard = Some(guard.to_owned());
        self.sequence.blocks.push(block);
        Ok(self)
    }

    /// Add sparse connector bounds in declaration order. Stage 1 checks the configured interface.
    ///
    /// # Errors
    /// [`BuildError::UnknownBlock`] when the owner has not been declared.
    pub fn port_bounds(
        mut self,
        block: &str,
        bounds: crate::PortBounds,
    ) -> Result<Self, BuildError> {
        let owner = self
            .sequence
            .blocks
            .iter_mut()
            .find(|b| b.name.as_str() == block)
            .ok_or_else(|| BuildError::UnknownBlock {
                block: block.to_owned(),
            })?;
        owner.ports.push(bounds);
        Ok(self)
    }

    fn push_assignment(
        mut self,
        block: &str,
        parameter: &str,
        value: ParamValue,
    ) -> Result<Self, BuildError> {
        check_identifier_syntax(parameter).map_err(|error| BuildError::InvalidParameterName {
            name: parameter.to_owned(),
            error,
        })?;
        let Some(target) = self
            .sequence
            .blocks
            .iter_mut()
            .find(|b| b.name.as_str() == block)
        else {
            return Err(BuildError::UnknownBlock {
                block: block.to_owned(),
            });
        };
        target
            .assignments
            .push(Assignment::new(Identifier::unchecked(parameter), value));
        Ok(self)
    }

    /// Assign a literal (or any [`ParamValue`]) to a parameter of a declared block.
    ///
    /// # Errors
    ///
    /// [`BuildError::UnknownBlock`] or [`BuildError::InvalidParameterName`].
    pub fn assign(
        self,
        block: &str,
        parameter: &str,
        value: impl Into<ParamValue>,
    ) -> Result<Self, BuildError> {
        self.push_assignment(block, parameter, value.into())
    }

    /// Assign a reference to a declared sequence parameter.
    ///
    /// # Errors
    ///
    /// [`BuildError::UnknownReference`], [`BuildError::UnknownBlock`] or
    /// [`BuildError::InvalidParameterName`].
    pub fn assign_ref(
        self,
        block: &str,
        parameter: &str,
        target: &str,
    ) -> Result<Self, BuildError> {
        if !self
            .sequence
            .params
            .iter()
            .any(|p| p.name.as_str() == target)
        {
            return Err(BuildError::UnknownReference {
                name: target.to_owned(),
            });
        }
        self.push_assignment(
            block,
            parameter,
            ParamValue::Ref(Identifier::unchecked(target)),
        )
    }

    /// Assign one element of an array parameter, named from the catalog `template` (`k_<i>`,
    /// `K_<row>_<col>`) and 1-based `indices` by [`oce_api::param_element_name`] (decision 15).
    ///
    /// # Errors
    ///
    /// [`BuildError::InvalidElementIndex`], or as [`SequenceBuilder::assign`].
    pub fn assign_element(
        self,
        block: &str,
        template: &str,
        indices: &[usize],
        value: impl Into<ParamValue>,
    ) -> Result<Self, BuildError> {
        let Some(name) = oce_api::param_element_name(template, indices) else {
            return Err(BuildError::InvalidElementIndex {
                template: template.to_owned(),
                indices: indices.to_vec(),
            });
        };
        self.push_assignment(block, &name, value.into())
    }

    /// Connect `source` to `target`, each `name` or `block.port`. What the endpoints name is
    /// the validator's.
    ///
    /// # Errors
    ///
    /// [`BuildError::MalformedEndpoint`].
    pub fn connect(mut self, source: &str, target: &str) -> Result<Self, BuildError> {
        let endpoint = |spelling: &str| -> Result<Endpoint, BuildError> {
            let parsed = Endpoint::parse(spelling);
            let ok = match &parsed {
                Endpoint::Boundary(name) => check_identifier_syntax(name.as_str()).is_ok(),
                Endpoint::Port { block, port } => {
                    check_identifier_syntax(block.as_str()).is_ok()
                        && check_identifier_syntax(port.as_str()).is_ok()
                }
            };
            ok.then_some(parsed)
                .ok_or_else(|| BuildError::MalformedEndpoint {
                    spelling: spelling.to_owned(),
                })
        };
        let connection = Connection::new(endpoint(source)?, endpoint(target)?);
        self.sequence.connections.push(connection);
        Ok(self)
    }

    /// The sequence, in authored order.
    #[must_use]
    pub fn build(self) -> Sequence {
        self.sequence
    }
}
