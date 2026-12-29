//! The report of a validation that refused nothing.

use oce_diag::Diagnostic;

/// The result of a successful [`validate`](crate::validate), and of each other call of this crate
/// that can warn: [`unify_attributes`](crate::unify_attributes),
/// [`unify_and_validate`](crate::unify_and_validate),
/// [`validate_block_parameters`](crate::validate_block_parameters),
/// [`validate_instance_parameters`](crate::validate_instance_parameters),
/// [`validate_changed_parameters`](crate::validate_changed_parameters) and
/// [`validate_model_parameters`](crate::validate_model_parameters).
///
/// The type carries `#[must_use]`, not only the calls: `?` takes the `Result` apart, and a marker on
/// a call says nothing about what is left (issue #1392). So this does not compile where warnings are
/// denied:
///
/// ```compile_fail
/// #![deny(unused_must_use)]
/// use oce_validate::{ValidationError, validate};
/// fn check(model: &oce_model::ModelGraph) -> Result<(), ValidationError> {
///     validate(model)?;
///     Ok(())
/// }
/// ```
///
/// Read the report, or ignore it on purpose:
///
/// ```
/// #![deny(unused_must_use)]
/// use oce_validate::{ValidationError, validate};
/// fn check(model: &oce_model::ModelGraph) -> Result<(), ValidationError> {
///     for warning in &validate(model)?.warnings {
///         eprintln!("{}: {}", warning.code, warning.message);
///     }
///     let _ = validate(model)?;
///     Ok(())
/// }
/// # check(&oce_model::ModelGraph::default()).unwrap();
/// ```
///
/// A later version can add a field, so no other crate can write one out:
///
/// ```compile_fail,E0639
/// use oce_validate::ValidateReport;
/// fn rebuild(row: ValidateReport) { let _ = ValidateReport { ..row }; }
/// ```
///
/// ```
/// use oce_validate::ValidateReport;
/// fn inspect(row: ValidateReport) { let ValidateReport { .. } = row; }
/// ```
#[must_use = "the report can hold warnings about the model or block that was checked: read `warnings`"]
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct ValidateReport {
    /// The `should`-level (warning) diagnostics, in the pinned deterministic order. The check passed
    /// whether or not a host reads them.
    pub warnings: Vec<Diagnostic>,
}
