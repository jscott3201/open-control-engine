//! Resolved port names and per-class authoring metadata, beside the revision-1 catalog
//! (GitHub #440; authoring-layer design note, decision 18).
//!
//! [`catalog()`](crate::catalog()) lists each class's ports at default parameters only, and names
//! them only for the 108 fixed-arity classes. An authoring tool needs the ports of a block as the
//! author configured it — a `MultiSum` with `nin = 3` has inputs `u_1`, `u_2`, `u_3` — and needs to
//! know which parameters it may set. [`class_ports`] and [`class_metadata`] answer both without a
//! dependency on `oce-blocks`, and without changing the canonical catalog: [`crate::CATALOG_JSON`],
//! [`crate::catalog_content_id`] and every class signature hash are untouched.
//!
//! # Port naming is an engine contract
//!
//! Scalar connectors keep their CDL name, even `Add.u1`; a vector connector `u[n]` is `u_1` … `u_n`;
//! a matrix connector `y[r, c]` is `y_1_1` … `y_r_c`, row-major (OBC §8.6). Names follow the block
//! the registry constructor builds from the parameters, so they always match the ports a load of
//! the same block would have, in the same order. See `docs/cdl-coverage.md`.
//!
//! # Array parameters
//!
//! [`ClassParameter::name`] spells an array parameter once, as a template (`k_<i>`,
//! `K_<row>_<col>`). [`param_element_name`] expands a template to the flattened element names the
//! CXF import mints (`k_1`, `K_2_1`), so a host can list one value per element.

use std::sync::{Arc, OnceLock};

use oce_blocks::ParamNameTemplate;
use oce_diag::Diagnostic;
use oce_model::{ParamTable as BlockParams, Value, ValueType};

use crate::catalog::project_default;
use crate::{CatalogDefault, CatalogPortKind};

pub use oce_blocks::{PARAM_COL_PLACEHOLDER, PARAM_INDEX_PLACEHOLDER, PARAM_ROW_PLACEHOLDER};

#[cfg(test)]
#[path = "class_ports_budget_tests.rs"]
mod budget_tests;
#[cfg(test)]
#[path = "class_ports_tests.rs"]
mod tests;

/// One resolved port of a configured block: its contract name and signal kind.
///
/// ```compile_fail,E0639
/// use oce_api::ClassPort;
/// fn rebuild(row: ClassPort) { let _ = ClassPort { ..row }; }
/// ```
///
/// ```
/// use oce_api::ClassPort;
/// fn inspect(row: ClassPort) { let ClassPort { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassPort {
    /// Contract name (`u_s`, `u_3`, `y_2_1`).
    pub name: String,
    /// CDL connector name, including any literal scalar suffix.
    pub connector: &'static str,
    /// Declared number of dimensions (0 scalar, 1 vector, 2 matrix).
    pub rank: u8,
    /// Signal kind.
    pub kind: CatalogPortKind,
}

/// The resolved interface of one class at one parameter set, in port index order.
///
/// ```compile_fail,E0639
/// use oce_api::ClassPorts;
/// fn rebuild(row: ClassPorts) { let _ = ClassPorts { ..row }; }
/// ```
///
/// ```
/// use oce_api::ClassPorts;
/// fn inspect(row: ClassPorts) { let ClassPorts { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassPorts {
    /// Canonical registered class path.
    pub class_path: &'static str,
    /// Inputs; `inputs[i]` is input port `i` of a block loaded with the same parameters.
    pub inputs: Vec<ClassPort>,
    /// Outputs; `outputs[i]` is output port `i` of a block loaded with the same parameters.
    pub outputs: Vec<ClassPort>,
}

/// Why [`class_ports`] or [`ClassPortsBudget::resolve`] refused. Only the budgeted
/// query can report a constructed-word or scalar-port crossing. Never a panic.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ClassPortsError {
    /// The class path is not a registered class.
    #[error("unknown block class `{class_path}`")]
    #[non_exhaustive]
    UnknownClass {
        /// The path as given.
        class_path: String,
    },
    /// The parameters violate the class's rules, exactly as a load would refuse them. Carries the
    /// load gate's error diagnostics. Match on [`Diagnostic::code`], a [`crate::DiagCode`]
    /// (`MissingRequiredParameter`, `ParameterOutOfRange`, `NonFiniteParameter`,
    /// `DuplicateParameter`, `ParameterKindMismatch`, …), whose `as_str()` spelling
    /// (`missing-required-parameter`, …) is the stable key; the offending parameter's name is in
    /// the human-readable `message`, and every subject names the block `block#0`.
    #[error("parameters of `{class_path}` are refused by its rules ({} diagnostic(s))", .diagnostics.len())]
    #[non_exhaustive]
    InvalidParameters {
        /// Canonical class path.
        class_path: &'static str,
        /// The error-severity diagnostics, in the load gate's deterministic order.
        diagnostics: Vec<Diagnostic>,
    },
    /// A port would share its local name with another port or parameter of the same class.
    #[error("`{}`: colliding local name `{}`", oce_diag::quoted_identifier(.class_path), oce_diag::quoted_identifier(.name))]
    #[non_exhaustive]
    NameCollision {
        /// Canonical path of the class whose declarations collide.
        class_path: &'static str,
        /// The ambiguous local name.
        name: String,
    },
    /// The configured block's ports could not be named. Unreachable for a table the rules
    /// accept (every registered class is tested); reported rather than guessed.
    #[error("ports of `{class_path}` cannot be named: {detail}")]
    #[non_exhaustive]
    Unresolvable {
        /// Canonical class path.
        class_path: &'static str,
        /// What did not fit.
        detail: String,
    },
    /// This probe would exceed the sequence's construction allowance (64-bit words).
    #[error("constructed blocks require {attempted} words through this block (limit {limit})")]
    #[non_exhaustive]
    ConstructedWordsExceeded {
        /// Cumulative words including this probe, saturated on overflow.
        attempted: u64,
        /// Maximum cumulative words.
        limit: usize,
    },
    /// This probe would exceed the sequence's scalar input and output allowance.
    #[error(
        "resolved inputs and outputs total {attempted} scalar ports through this block (limit {limit})"
    )]
    #[non_exhaustive]
    ScalarPortsExceeded {
        /// Cumulative scalar ports including this probe, saturated on overflow.
        attempted: usize,
        /// Maximum cumulative scalar ports.
        limit: usize,
    },
}

/// One authoring pass's probe budget. Start with [`Default::default`] per sequence.
/// Counts constructed buffers (4,194,304 64-bit words) and scalar ports (65,536,
/// since each needs its own CXF graph node). Neither is a bound on allocator bytes.
#[derive(Debug, Default)]
pub struct ClassPortsBudget {
    constructed: oce_blocks::ConstructedBudget,
    ports: usize,
}

impl ClassPortsBudget {
    /// Like [`class_ports`], charging the constructed block and both sides of its resolved
    /// signature before naming. Charges stand even if naming fails or the caller drops the result.
    ///
    /// # Errors
    ///
    /// Class and parameter errors precede charging. [`ClassPortsError::ConstructedWordsExceeded`]
    /// takes precedence and changes neither counter. [`ClassPortsError::ScalarPortsExceeded`]
    /// keeps the construction charge for work performed but does not charge the ports.
    /// Both end the pass: do not retry with this budget. Naming errors follow as in [`class_ports`].
    pub fn resolve(
        &mut self,
        class_path: &str,
        params: &[(&str, Value)],
    ) -> Result<ClassPorts, ClassPortsError> {
        resolve(class_path, params, Some(self))
    }
}

/// Resolve the named ports of `class_path` configured with `params`.
///
/// `params` are ground parameter values by flattened name, as a CXF load would bind them: a
/// scalar by its CDL name (`nin`), an array element by its flattened name (`k_2`, see
/// [`param_element_name`]). Parameters left out take the class default. The table is first
/// checked against the class's rules by the same checks a load runs, so a table a load would
/// refuse is refused here instead of being named. Pure; allocates the result. For a sequence
/// use [`ClassPortsBudget::resolve`] instead: this one-off query has no aggregate limits.
///
/// # Errors
///
/// [`ClassPortsError::UnknownClass`] for an unregistered path,
/// [`ClassPortsError::InvalidParameters`] for a table the class rules refuse,
/// [`ClassPortsError::NameCollision`] for overlapping port or parameter names, and
/// [`ClassPortsError::Unresolvable`] if the constructed block cannot be named. Never panics.
pub fn class_ports(
    class_path: &str,
    params: &[(&str, Value)],
) -> Result<ClassPorts, ClassPortsError> {
    resolve(class_path, params, None)
}

fn resolve(
    class_path: &str,
    params: &[(&str, Value)],
    budget: Option<&mut ClassPortsBudget>,
) -> Result<ClassPorts, ClassPortsError> {
    let Some(entry) = oce_blocks::lookup(class_path) else {
        return Err(ClassPortsError::UnknownClass {
            class_path: class_path.to_owned(),
        });
    };
    let table = BlockParams {
        values: params
            .iter()
            .map(|(name, value)| (Arc::from(*name), value.clone()))
            .collect(),
    };
    if let Err(error) = oce_validate::validate_block_parameters(entry.class_path, &table) {
        return Err(ClassPortsError::InvalidParameters {
            class_path: entry.class_path,
            diagnostics: error.diagnostics,
        });
    }
    let ports = probe(entry, &table, budget)?;
    let project = |ports: Vec<oce_blocks::ResolvedPort>| -> Vec<ClassPort> {
        ports
            .into_iter()
            .map(|port| ClassPort {
                name: port.name,
                connector: port.connector,
                rank: port.rank,
                kind: match port.kind {
                    oce_blocks::PortKind::Real => CatalogPortKind::Real,
                    oce_blocks::PortKind::Integer => CatalogPortKind::Integer,
                    oce_blocks::PortKind::Boolean => CatalogPortKind::Boolean,
                },
            })
            .collect()
    };
    Ok(ClassPorts {
        class_path: ports.class_path,
        inputs: project(ports.inputs),
        outputs: project(ports.outputs),
    })
}

/// Construct, charge and name one validated table. Drop the block before projection.
fn probe(
    entry: &oce_blocks::RegistryEntry,
    table: &BlockParams,
    budget: Option<&mut ClassPortsBudget>,
) -> Result<oce_blocks::ResolvedPorts, ClassPortsError> {
    // For no declared frame period: a period changes a block's state length and never its ports.
    let block = (entry.make)(table);
    let signature = block.resolved_signature();
    if let Some(budget) = budget {
        budget
            .constructed
            .charge(block.as_ref())
            .map_err(|attempted| ClassPortsError::ConstructedWordsExceeded {
                attempted,
                limit: oce_blocks::MAX_CONSTRUCTED_WORDS,
            })?;
        let attempted = budget
            .ports
            .saturating_add(signature.inputs.len())
            .saturating_add(signature.outputs.len());
        if attempted > oce_cxf::MAX_DOCUMENT_NODES {
            return Err(ClassPortsError::ScalarPortsExceeded {
                attempted,
                limit: oce_cxf::MAX_DOCUMENT_NODES,
            });
        }
        budget.ports = attempted;
    }
    oce_blocks::ports_for_signature(&signature, table).map_err(|error| match error {
        oce_blocks::ResolvedPortsError::NameCollision { owner, name, .. } => {
            ClassPortsError::NameCollision {
                class_path: owner,
                name,
            }
        }
        other => ClassPortsError::Unresolvable {
            class_path: entry.class_path,
            detail: other.to_string(),
        },
    })
}

/// One parameter of a class, as an author sees it.
///
/// ```compile_fail,E0639
/// use oce_api::ClassParameter;
/// fn rebuild(row: ClassParameter) { let _ = ClassParameter { ..row }; }
/// ```
///
/// ```
/// use oce_api::ClassParameter;
/// fn inspect(row: ClassParameter) { let ClassParameter { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct ClassParameter {
    /// CDL name, or the array template (`k_<i>`, `K_<row>_<col>`) for an array parameter.
    pub name: &'static str,
    /// The value type an assignment must have; for an array template, the element type.
    pub value_type: ValueType,
    /// The authored default, as [`crate::catalog()`] reports it: a literal,
    /// [`CatalogDefault::Derived`] (computed from other parameters unless assigned), or
    /// [`CatalogDefault::Required`] (no default; the author must assign it). The `TimeTable`
    /// sources' rule-only `table_<row>_<col>` is `Required`.
    pub default: CatalogDefault,
    /// Whether an author may assign this parameter: false only for the parameters of an
    /// engine-reserved lowering identity, which no author can spell. A derived default is
    /// settable: upstream CDL declares every one as a plain, overridable `parameter` (GitHub #440,
    /// amendment of 2026-11-08).
    pub settable: bool,
}

/// Authoring metadata for one registered class. Not part of the revision-1 catalog JSON.
///
/// ```compile_fail,E0639
/// use oce_api::ClassMetadata;
/// fn rebuild(row: ClassMetadata) { let _ = ClassMetadata { ..row }; }
/// ```
///
/// ```
/// use oce_api::ClassMetadata;
/// fn inspect(row: ClassMetadata) { let ClassMetadata { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct ClassMetadata {
    /// Canonical registered class path.
    pub class_path: &'static str,
    /// One sentence: the upstream Modelica class description string where a vendored source
    /// exists, otherwise an engine-written sentence. Never empty.
    pub description: &'static str,
    /// The class's authored parameter defaults in declaration order, then any parameter only a
    /// rule names (the `TimeTable` sources' `table_<row>_<col>`).
    pub parameters: Vec<ClassParameter>,
}

/// Authoring metadata for every registered class, in the same deterministic order as
/// [`catalog()`](crate::catalog()). The first call allocates once; never panics.
#[must_use]
pub fn class_metadata() -> &'static [ClassMetadata] {
    static METADATA: OnceLock<Vec<ClassMetadata>> = OnceLock::new();
    METADATA.get_or_init(|| {
        oce_blocks::catalog()
            .iter()
            .map(|entry| ClassMetadata {
                class_path: entry.class_path,
                description: oce_blocks::class_description(entry.class_path).unwrap_or_default(),
                parameters: oce_blocks::class_parameters(entry.class_path)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|parameter| ClassParameter {
                        name: parameter.name,
                        value_type: parameter.value_type,
                        default: project_default(parameter.default),
                        settable: parameter.settable,
                    })
                    .collect(),
            })
            .collect()
    })
}

/// The flattened parameter name of the element at 1-based `indices` of a catalog parameter
/// `template`: `("k_<i>", [2])` is `k_2`, `("K_<row>_<col>", [2, 1])` is `K_2_1`, and a scalar
/// name with no indices is itself. These are the names the CXF import mints for a preserved array
/// and the names [`class_ports`] reads.
///
/// Returns `None` when the number of indices is not the template's rank or an index is zero.
#[must_use]
pub fn param_element_name(template: &str, indices: &[usize]) -> Option<String> {
    ParamNameTemplate::parse(template).element_name(indices)
}
