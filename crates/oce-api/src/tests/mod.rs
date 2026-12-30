//! In-crate facade tests grouped by scenario.

mod algebraic_loop_diagnostics;
mod authority_claims_tests;
mod blob_dual_path_tests;
mod boundary_alias_tests;
mod change_list_load_agreement_tests;
mod change_list_tests;
pub(crate) mod common;
mod comparison_hysteresis_model_tests;
mod continuous_loop_diagnostics;
mod contract_schemas;
mod diagnostics_access;
mod error_log_texts;
mod error_texts;
// The integration tests' flat-document builder, read in place (`oce_api` is this crate here).
#[path = "../../tests/support/event_documents.rs"]
mod event_documents;
mod frame_bindings_tests;
mod frozen_surface;
mod left_out_parameter_model_tests;
mod load_build_tick;
mod matrix_reduction_block_loop;
mod param_rule_agreement_tests;
mod parameters_given_twice_tests;
mod params_finite_tests;
mod params_schedule_shape_tests;
mod params_tests;
mod pid_derivative_time_model_tests;
mod pre_execution_profile_tests;
mod projection_tests;
mod reset_pid_block_loop;
mod resume_constructed_budget_tests;
mod resume_findings_budget_tests;
mod resume_schedule_check_tests;
mod slew_rate_model_tests;
mod source_smallest_value_model_tests;
mod state_body_refusal_tests;
mod state_codec_tests;
mod state_compatibility_tests;
mod state_continuation_tests;
pub(crate) mod state_family_tests;
mod state_format_golden_tests;
mod state_frame_period_tests;
pub(crate) mod state_images;
mod state_lifecycle_tests;
mod state_lowering_tests;
mod state_manifest_refusal_tests;
mod state_portability_tests;
mod state_resource_tests;
mod state_restore_shape_tests;
mod state_restore_validation_tests;
mod state_skipped_total_tests;
mod state_tests;
mod state_time_boundary_tests;
#[path = "../../tests/support/text_budget.rs"]
mod text_budget;
mod time_table_edits_tests;
mod variable_pulse_model_tests;
mod watch_tests;

#[path = "../../../oce-graph/tests/support/frame_schedule.rs"]
mod frame_schedule;
mod word_checks;
