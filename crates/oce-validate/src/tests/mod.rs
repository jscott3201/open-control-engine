//! Deep-gate test matrix for `oce-validate`. Per the safety-critical testing standard, this covers
//! each rule adversarially (boundary in-degrees, wrong directions, cross-type joins, mistyped ports),
//! the §7.10 cluster algorithm (conflict / one-sided propagation / fan-out / exact-string +
//! signed-zero tripwires / min/max bounds), the panic-free contract on malformed hand-built graphs
//! (out-of-range ids, tag-invariant violations), and determinism (repeat runs bit-identical; the full
//! sort key).
//!
//! Split across submodules to honor the 700-LOC/file cap; shared builders live in [`common`].

mod block_parameters;
mod boundary_outputs;
pub(crate) mod common;
mod crossed_bounds;
mod determinism;
mod diagnostic_budget;
mod diagnostic_quotations;
mod extent_agreement;
mod finite_bounds;
mod label_budget;
mod matrix_gain_shape;
mod params;
mod params_finite;
mod params_required;
mod params_slew_rates;
mod params_sources;
mod probe_budget;
mod reals_matrix;
mod routing_defaulted_selectors;
mod routing_real;
mod routing_typed;
mod shared_paths;
mod signal_components;
mod source_timetable;
mod source_timetable_absent_cells;
mod structural;
mod unification;
