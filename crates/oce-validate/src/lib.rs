#![forbid(unsafe_code)]
// Bit-exact is the law here: §7.10 numeric-bound agreement compares `f64` by `to_bits`,
// never by `==`/ε. `clippy::float_cmp` is pedantic-tier (not in the workspace `-D warnings` set), so
// without this deny a regression from `to_bits` to `==` would silently flip `-0.0`/`+0.0` to
// "agree" and `NaN`/`NaN` to "conflict" — and pass every test + the default clippy gate. Deny it so
// any raw `f64` comparison in this gate is a build error, not just a missed test.
#![deny(clippy::float_cmp)]
//! `oce-validate` — the authoritative **deep load-conformance gate** for the Open Control Engine.
//!
//! After the `oce-cxf` resolver's minimal structural fail-fast (duplicate `@id`, unresolved
//! endpoints, CXF interface arity) and its array-parameter normalization, this crate is the gate
//! that decides whether a flattened [`ModelGraph`] may be built and ticked. It enforces:
//!
//! 1. **Arena id integrity**: every `BlockId` is dense/unique, every connector's owning block id is
//!    in range, and every block input/output connector id is in range before `oce-graph` indexes
//!    arenas by raw ids.
//! 2. **Boundary-output integrity**: every declared output aliases an in-range `Out` connector and
//!    carries the attribute variant for that connector's value type.
//! 3. **Boundary-aware single assignment** (§7.10 / §9.1.5): every `In` connector has in-degree
//!    exactly 1, except a declared external boundary input (`ModelGraph::external_inputs`, the AD-2
//!    elision), which must have in-degree 0 because the host frame drives it.
//! 4. **Per-connection direction + value type** (§9.1.6): `from` is an output, `to` an input, and
//!    the two share a [`oce_model::ValueType`] (CDL forbids implicit coercion).
//! 5. **Block interface arity + connector type ↔ block-signature port-kind** agreement (AD-8, §7.8):
//!    a block's port counts and each connector's declared value type must match the native block
//!    class signature — the reason this crate depends on `oce-blocks`. Without it a malformed graph
//!    could reach the hot-path readers/emitters and panic or silently coerce to a type-zero. Each
//!    block is constructed to read its signature and dropped, and those constructions are charged
//!    to one [`oce_blocks::ConstructedBudget`]: the first block that takes them past
//!    [`oce_blocks::MAX_CONSTRUCTED_WORDS`] is one [`oce_diag::DiagCode::ResourceLimitExceeded`]
//!    error on it, and no later block is constructed or compared (issue #722).
//! 6. **§7.10 attribute unification** (doc 02 §9 R13.1–R13.4): the unified attributes
//!    (`quantity`, `unit`, `min`, `max`) must agree across a connected cluster, including declared
//!    boundary outputs that alias a source connector (`shall`-error on conflict —
//!    [`oce_diag::DiagCode::UnitQuantityMismatch`] / [`oce_diag::DiagCode::BoundMismatch`] — and
//!    propagation when one-sided, R13.1/R13.2); divergent `displayUnit` is an advisory
//!    `should`-warning (R13.3); `nominal`/`unbounded` are the only attributes not unified (R13.4).
//! 7. **Finite numeric attributes**: every Real connector and boundary declaration `min`, `max`
//!    and `nominal` is finite ([`oce_diag::DiagCode::NonFiniteBound`]); checked before
//!    unification, which would otherwise compare and propagate a `NaN` bound. In the same pass,
//!    every bound pair must be uncrossed (`min <= max`, [`oce_diag::DiagCode::CrossedBounds`]),
//!    on each connector and declaration and across a boundary input and the child inputs it
//!    drives; a crossing created by propagation is refused after unification (issue #378).
//! 8. **Parameter finiteness** (issue #362): every Real parameter value on every block, including
//!    each flattened element of a Real array parameter, must be finite — `NaN`/`±inf` is a
//!    [`oce_diag::DiagCode::NonFiniteParameter`] error regardless of class. It suppresses **all**
//!    of that block's class-level parameter rules (which presume finite operands) — range and
//!    ordering rules, but also its `MissingRequiredParameter`, `ParameterKindMismatch` and
//!    array/matrix/time-table shape diagnostics — so those surface only once the non-finite value
//!    is fixed. The load fails either way. See [`parameter_value_is_finite`].
//! 9. **A `Stage` with no hold** (issue #879): a `CDL.Integers.Stage` whose `holdDuration` is
//!    zero loads with one [`oce_diag::DiagCode::StageZeroHold`] warning, since its output can
//!    then latch for good. It is raised beside the class rules, never as one, so it moves no
//!    class signature hash; [`validate`] and [`validate_block_parameters`] both raise it.
//!
//! # A bounded answer
//!
//! Each pass ([`validate`], [`unify_attributes`], [`validate_block_parameters`]) collects its
//! diagnostics in one [`oce_diag::DiagnosticList`], the list the CXF reader holds too: at most
//! [`oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES`] (8 MiB) of message and subject text, a subject counted
//! for every diagnostic that carries it. The first diagnostic that does not fit ends the list;
//! it and every later one are counted, and the pass's diagnostics close with one
//! [`oce_diag::DiagCode::ResourceLimitExceeded`] error, after the sorted ones, that states the count
//! and names the first left out. That error refuses the model even when everything left out was
//! a warning, so a model never passes with warnings missing (issue #726, the ruling of GitHub #713
//! for the reader's list). [`unify_and_validate`] returns its two passes' warnings together, so at
//! most twice the budget. A rule that could raise a finding per element of a parameter-declared
//! shape (a table's cells, a vector's defaulted elements) raises one finding for the shape
//! instead, and its work is bounded by the parameters the block carries, never by the shape.
//!
//! It reports problems in the **shared `oce-diag` vocabulary** (AD-4) — the same
//! [`oce_diag::Diagnostic`] the resolver emits — so `oce-api`'s `LoadReport.warnings` is one
//! uniform stream with no dialect translation. It is **Group A** (no store, no database) and reads
//! the `oce-blocks` registry only to classify connectors, never to compute signals.
//!
//! # API shape
//!
//! - [`validate`] — a **pure** checker: reads the graph, returns `should`-warnings on success or a
//!   [`ValidationError`] of `shall`-errors on failure. Never mutates.
//! - [`unify_attributes`] — runs §7.10 unification, which **mutates** the graph (R13.2 propagates
//!   one-sided unified attributes to unset connector and boundary-alias peers). Returns warnings /
//!   [`ValidationError`] likewise. A failing call leaves all attributes unchanged.
//! - [`check_label_budget`] — the budget on the labels connectors carry after unification
//!   (issue #815), its own pass after [`validate`] so a document's own defects are reported first
//!   (issue #817). Never mutates.
//! - [`unify_and_validate`] — unify (so propagation lands before the structural checks read the
//!   graph), validate, then the label budget, concatenating the warning streams. Any failure
//!   leaves all attributes unchanged. `oce-api` runs the same three passes one at a time.
//!
//! The deep gate is implemented against hand-built and CXF-resolved graphs. Attribute extraction
//! from CXF feeds this gate, and hand-built tests exercise the unification rules directly.

use crate::findings::Findings;
use oce_diag::Diagnostic;
use oce_model::{ModelGraph, Value};

mod findings;
mod rules;

#[cfg(test)]
mod tests;

/// A validation failure carrying the `shall`-level (error-severity) [`oce_diag::Diagnostic`]s that
/// blocked the load. Warnings, when present, are returned on the success path instead.
///
/// ```compile_fail,E0639
/// use oce_validate::ValidationError;
/// fn rebuild(row: ValidationError) { let _ = ValidationError { ..row }; }
/// ```
///
/// ```
/// use oce_validate::ValidationError;
/// fn inspect(row: ValidationError) { let ValidationError { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, thiserror::Error)]
#[error("validation failed with {} shall-level diagnostic(s)", .diagnostics.len())]
pub struct ValidationError {
    /// The `shall`-level (error) diagnostics, in the pinned deterministic order.
    pub diagnostics: Vec<Diagnostic>,
}

impl ValidationError {
    /// Take the producer's diagnostics in their original order, without sorting or filtering.
    /// Does not check severity or require a nonempty list.
    ///
    /// ```
    /// use oce_diag::{DiagCode, Diagnostic};
    /// use oce_validate::ValidationError;
    ///
    /// let first = Diagnostic::error(DiagCode::UnitQuantityMismatch, "first").with_subject("z");
    /// let next = Diagnostic::error(DiagCode::UnitQuantityMismatch, "next").with_subject("a");
    /// let error = ValidationError::from_diagnostics(vec![first.clone(), next.clone(), first.clone()]);
    /// assert_eq!(error.diagnostics, [first.clone(), next, first]);
    /// ```
    #[must_use]
    pub fn from_diagnostics(diagnostics: Vec<Diagnostic>) -> Self {
        Self { diagnostics }
    }
}

/// Whether `value` satisfies the engine-wide parameter finiteness rule (issue #362).
///
/// Every Real parameter value must be finite: `NaN`, `+inf` and `-inf` return `false`. Every
/// non-Real value (Integer, Boolean, String, Enum) returns `true`, because none of those domains
/// has a non-finite member; an Integer promoted to Real is always finite. This one predicate backs
/// both the load gate ([`validate`], which reports
/// [`oce_diag::DiagCode::NonFiniteParameter`]) and `oce-api`'s tune-at-rest `set_param`, so the
/// two cannot disagree. Pure, total and panic-free.
#[must_use]
pub fn parameter_value_is_finite(value: &Value) -> bool {
    !matches!(value, Value::Real(v) if !v.is_finite())
}

/// Validate a flattened model **without mutating it** (the structural, type, and parameter gates
/// above).
///
/// Returns the `should`-level warnings on success, or a [`ValidationError`] of the `shall`-level
/// diagnostics on failure. Total and panic-free on any graph (`08` R-ERR-1).
///
/// # Errors
/// Returns [`ValidationError`] if any `shall`-level rule is violated.
pub fn validate(model: &ModelGraph) -> Result<Vec<Diagnostic>, ValidationError> {
    let mut diags = Findings::default();
    rules::check_arena_ids(model, &mut diags);
    rules::check_boundary_outputs(model, &mut diags);
    rules::check_finite_bounds(model, &mut diags);
    rules::check_crossed_bounds(model, &mut diags);
    rules::check_single_assignment(model, &mut diags);
    rules::check_connections(model, &mut diags);
    rules::check_port_types(model, &mut diags);
    rules::check_block_params(model, &mut diags);
    finish(model, diags)
}

/// Check one block's resolved parameter table against its class's registry parameter rules —
/// the parameter part of [`validate`], for a block that is not part of a model.
///
/// Builds a one-block, port-less model and runs exactly the load gate's parameter checks on it:
/// duplicate names, the engine-wide finiteness rule, enum ordinals and every class rule. An
/// unregistered `class_path` gets only the class-independent checks, as at load (the caller owns
/// the unknown-class error). Diagnostic subjects name the block `block#0`. This is what
/// `oce_api::class_ports` refuses an invalid table with before it names any port (GitHub #440).
/// Total and panic-free; cost is the load gate's cost for one block.
///
/// # Errors
/// Returns [`ValidationError`] with the error-severity diagnostics when any rule is violated;
/// otherwise the warning-severity diagnostics (for example equal hysteresis bounds).
pub fn validate_block_parameters(
    class_path: &str,
    params: &oce_model::ParamTable,
) -> Result<Vec<Diagnostic>, ValidationError> {
    let mut model = ModelGraph::default();
    model.blocks.push(oce_model::BlockInstance {
        id: oce_model::BlockId(0),
        class_iri: std::sync::Arc::from(class_path),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: params.clone(),
        decl_order: 0,
        instance_iri: None,
    });
    let mut diags = Findings::default();
    rules::check_block_params(&model, &mut diags);
    finish(&model, diags)
}

/// Run §7.10 attribute unification (doc 02 §9 R13.1–R13.3), **mutating** the graph to propagate a
/// one-sided unit, quantity, or bound to its unset connector and boundary-output peers (R13.2).
///
/// A non-finite `min`, `max` or `nominal` is refused first, as
/// [`oce_diag::DiagCode::NonFiniteBound`], and so is a crossed `min > max`, as
/// [`oce_diag::DiagCode::CrossedBounds`]; then nothing is unified or propagated. A crossing that
/// propagation itself creates (one member's `min` meeting another's `max`) is refused after
/// propagation, and the propagation is rolled back.
///
/// Returns the `should`-level warnings (e.g. divergent `displayUnit`, R13.3) on success, or a
/// [`ValidationError`] of unit, quantity, or bound conflicts (R13.1) on failure. Order-independent (a
/// gather-then-decide cluster algorithm) and panic-free on any graph. Failure is transactional: no
/// connector or boundary-output attribute propagation remains applied.
///
/// The labels propagation gives each connector are not counted here: [`check_label_budget`] is
/// its own pass, run after [`validate`] (issue #817). A caller of this function must run
/// [`check_label_budget`] on the unified graph itself to keep the 8 MiB bound
/// ([`unify_and_validate`] does). Propagation shares one allocation of each label, so a document
/// past that budget costs nothing for each connector until it is counted.
///
/// # Errors
/// Returns [`ValidationError`] if any Real attribute is non-finite, if any bound pair is crossed,
/// or if any cluster declares
/// conflicting unit, quantity, or bound values (R13.1).
pub fn unify_attributes(model: &mut ModelGraph) -> Result<Vec<Diagnostic>, ValidationError> {
    let mut diags = Findings::default();
    // Unification compares and propagates bounds, so a non-finite one is refused first: it is
    // the root cause, and a NaN bound would otherwise also surface as a bound mismatch.
    rules::check_finite_bounds(model, &mut diags);
    if diags.is_empty() {
        rules::unify_clusters(model, &mut diags);
        // Signal diagnostics are already ordered by full subject and field, before
        // excerpting. Structural ordering by connector number would undo that order.
        let (list, _) = diags.into_parts();
        let (mut listed, closing) = list.into_parts();
        listed.extend(closing);
        return partition(listed);
    }
    finish(model, diags)
}

/// Refuse a model whose connectors and declared boundary outputs carry more than 8 MiB of
/// `unit`, `quantity` and `displayUnit` labels, as one
/// [`oce_diag::DiagCode::ResourceLimitExceeded`] error naming the total and no subject
/// (issue #815).
///
/// Meant to run after [`unify_attributes`] and [`validate`] (issue #817, owner ruling of
/// 2026-11-28): a label one output spells and unification gives to `n` inputs counts `n + 1`
/// times, and a document's own defects, which [`validate`] reports, win over the size of its
/// labels. The count reads each label's length, never its text, and allocates nothing on
/// success. The total does not depend on order. Never mutates; panic-free on any graph.
///
/// # Errors
/// Returns [`ValidationError`] carrying the one `resource-limit-exceeded` error past the budget.
pub fn check_label_budget(model: &ModelGraph) -> Result<(), ValidationError> {
    let mut diags = Findings::default();
    rules::check_label_budget(model, &mut diags);
    if diags.is_empty() {
        return Ok(());
    }
    finish(model, diags).map(drop)
}

/// [`unify_attributes`] (propagation lands first), then [`validate`], then
/// [`check_label_budget`], concatenating the warning streams (unification warnings first, then
/// structural). Short-circuits to the first failing stage's [`ValidationError`]. Failure is
/// transactional: no connector or boundary-output attribute propagation remains applied.
///
/// # Errors
/// Returns [`ValidationError`] from whichever stage first finds a `shall`-level violation.
pub fn unify_and_validate(model: &mut ModelGraph) -> Result<Vec<Diagnostic>, ValidationError> {
    let inputs = model.boundary_inputs.clone();
    let connector_attrs = model
        .connectors
        .iter()
        .map(|connector| connector.attrs.clone())
        .collect::<Vec<_>>();
    let boundary_attrs = model
        .boundary_outputs
        .iter()
        .map(|output| output.attrs.clone())
        .collect::<Vec<_>>();
    let result = (|| {
        let mut warnings = unify_attributes(model)?;
        let validate_warnings = validate(model)?;
        check_label_budget(model)?;
        warnings.extend(validate_warnings);
        Ok(warnings)
    })();
    if result.is_err() {
        model.boundary_inputs = inputs;
        for (connector, attrs) in model.connectors.iter_mut().zip(connector_attrs) {
            connector.attrs = attrs;
        }
        for (output, attrs) in model.boundary_outputs.iter_mut().zip(boundary_attrs) {
            output.attrs = attrs;
        }
    }
    result
}

/// Sort the listed diagnostics into the pinned deterministic order and append the list's closing
/// error, when the list ended, after them; then partition: any error fails the load (returning
/// only the errors, for a correct `shall`-count), otherwise the (all-warning) stream is the
/// success value. A list that ended always fails, since its closing error is an error.
fn finish(model: &ModelGraph, diags: Findings) -> Result<Vec<Diagnostic>, ValidationError> {
    let conn_of_iri = rules::conn_of_iri(model);
    let (list, sources) = diags.into_parts();
    let (listed, closing) = list.into_parts();
    let mut diags = rules::finalize_diags(listed, &conn_of_iri, &sources);
    diags.extend(closing);
    partition(diags)
}

fn partition(diags: Vec<Diagnostic>) -> Result<Vec<Diagnostic>, ValidationError> {
    if oce_diag::has_errors(&diags) {
        let diagnostics = diags.into_iter().filter(Diagnostic::is_error).collect();
        Err(ValidationError::from_diagnostics(diagnostics))
    } else {
        Ok(diags)
    }
}
