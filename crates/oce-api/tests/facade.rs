//! The facade's integration tests, compiled as one test binary.
//!
//! Cargo builds each file under `tests/` as its own binary by default, and under the release
//! profile (`lto = "thin"`, `codegen-units = 1`) every binary links the whole dependency graph
//! again: that linking was most of the determinism subset's release build (GitHub #504). Here each
//! file is a module instead. It keeps its file name, so it still mirrors the source module it
//! exercises, and nextest reports its tests as `oce-api::facade <file>::<test>`.
//!
//! `Cargo.toml` sets `autotests = false` and lists every test binary with the reason it is one.
//! A few files stay their own binary because a gate step, a workflow or a documented command
//! selects them by name. The files that measure heap allocations are the modules of
//! `facade_allocation_census.rs` instead, which links `allocation-counter`'s counting global
//! allocator, so no test in either binary runs under a different allocator than it did alone.
//! With discovery off a new file under `tests/` would compile into nothing; the layout check at
//! the end of this file refuses that, and a file compiled more than once.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

// Helpers that several modules share, declared once for the whole binary.
#[path = "support/blob_corpus.rs"]
mod blob_corpus;
#[path = "support/blob_declared.rs"]
mod blob_declared;
#[path = "support/blob_image.rs"]
mod blob_image;
#[path = "support/blob_models.rs"]
mod blob_models;
#[path = "support/blob_summary_facts.rs"]
mod blob_summary_facts;
#[path = "support/content_id_corpus.rs"]
mod content_id_corpus;
#[path = "../../oce-conformance/tests/g36_freeze_protection_heating_coil_continuous_time/continuous_pi.rs"]
mod continuous_pi;
#[path = "support/event_documents.rs"]
mod event_documents;
#[path = "../../../tests/expected_error.rs"]
mod expected_error;
expected_error::comparable!(oce_api::BlobError, oce_api::ReplayError);
#[path = "../../oce-graph/tests/support/frame_schedule.rs"]
mod frame_schedule;
#[path = "support/frame_trace.rs"]
mod frame_trace;
#[path = "support/left_out_cases.rs"]
mod left_out_cases;
#[path = "support/moving_average.rs"]
mod moving_average;
#[path = "support/parameter_documents.rs"]
mod parameter_documents;
#[path = "support/text_budget.rs"]
mod text_budget;

mod array_extent;
mod authored_point_identity;
mod blob_constructed_budget;
mod blob_continuous_loop;
mod blob_element_shapes;
mod blob_event_input_schedule;
mod blob_frame_period;
mod blob_fuzz;
mod blob_hostile_bytes;
mod blob_hostile_io_schedule;
mod blob_hostile_model;
mod blob_old_layout;
mod blob_refusal_precedence;
mod blob_semantic_seam;
mod blob_summary;
mod blob_summary_acceptance;
mod blob_summary_hostile;
mod boundary_output_attrs;
mod boundary_output_enumeration;
mod canonical_enumerations;
mod catalog_contract;
mod checked_corpus;
mod checked_execution;
mod class_ports;
mod class_ports_import;
mod comparison_hysteresis;
mod comparison_memory;
mod compatibility;
mod composite_import;
mod composition_identity;
mod conditional_guard_expressions;
mod connector_admission;
mod content_id_behaviour;
mod content_id_cases;
mod content_id_changes;
mod content_id_permutations;
mod content_id_state_layout;
mod content_id_worked_examples;
mod context_expansion_identity;
mod core_crates_hash_free;
mod crossed_bounds;
mod cxf_diagnostic_list_bound;
mod cxf_empty_block_class;
mod cxf_namespace_and_label;
mod cxf_nested_boundary_units;
mod cxf_property_key_spellings;
mod cxf_repeated_members;
mod cxf_shared_parameter_identity;
mod cxf_unit_spellings;
mod declared_frame_period;
mod declared_output_lookup;
mod derived_connector_types;
mod device_filtered_inventory;
mod double_driver_refusals;
mod element_name_spelling;
mod engine_0_10_0_artefacts;
mod engine_0_11_0_artefacts;
mod engine_0_12_0_artefacts;
mod engine_0_13_0_artefacts;
mod engine_0_5_0_artefacts;
mod engine_0_6_0_artefacts;
mod engine_0_7_0_artefacts;
mod engine_0_8_0_artefacts;
mod engine_0_9_0_artefacts;
mod engineering_inventory;
mod enumerations;
mod event_input_feedback;
mod event_input_ordering;
mod execute_frame;
mod execute_frame_preservation;
mod expected_error_controls;
mod explicit_quantities;
mod export_cxf;
mod finite_frame_inputs;
mod finite_time_step;
mod frame_assertions;
mod frame_driver_ownership;
mod frame_purity;
mod frame_refusals;
mod g36_air_economizer_high_limits;
mod g36_cooling_only_active_air_flow;
mod g36_cooling_only_alarms;
mod g36_cooling_only_controller;
mod g36_cooling_only_dampers;
mod g36_cooling_only_system_requests;
mod g36_economizer_controller;
mod g36_economizer_enable;
mod g36_economizer_limits_common;
mod g36_economizer_modulations_reliefs;
mod g36_economizer_modulations_return_fan;
mod g36_economizer_modulations_return_fan_relief_damper;
mod g36_freeze_protection;
mod g36_generic_time_suppression;
mod g36_outdoor_airflow_ahu;
mod g36_outdoor_airflow_sumzone;
mod g36_outdoor_airflow_title24_ahu;
mod g36_outdoor_airflow_title24_sumzone;
mod g36_plant_requests;
mod g36_reheat_overrides;
mod g36_relief_damper;
mod g36_relief_fan;
mod g36_relief_fan_group;
mod g36_return_fan_airflow_tracking;
mod g36_return_fan_direct_pressure;
mod g36_sequences;
mod g36_thermal_zones_control_loops;
mod g36_thermal_zones_zone_states;
mod g36_trim_and_respond;
mod g36_ventilation_zones_ashrae62_1_setpoints;
mod hash_order_independence;
mod integer_range_bindings;
mod integer_respelling_identity;
mod integer_table_cells;
mod last_frame_time;
mod latch_clear_state;
#[path = "support/latch_frames.rs"]
mod latch_frames;
mod leaf_guard_types;
mod left_out_parameters;
mod library_rule_frame_period;
mod library_rule_state_continuation;
mod line_support_point_warning;
mod load_cxf_trace;
mod native_pass_through;
mod non_finite_bounds;
mod non_finite_composite_parameters;
mod non_finite_input_policy;
mod non_finite_parameters;
mod param_findings;
mod param_schedule_shape;
mod parameter_kinds;
mod parameter_scope_kinds;
mod pid_anti_windup_frame_period;
mod pid_derivative_time;
mod prepare_frame_preservation;
mod previous_time_class_bits;
mod real_parameter_literals;
mod reals_previous_time_layout;
mod release_fallback;
mod replay_matrix;
mod run_seed_children;
mod sample_trigger_negative_start;
mod semantic_dictionary;
mod settled_event_state;
mod settled_rule_census;
mod settled_rule_classes;
mod settled_rule_differential;
#[path = "support/settled_rule_documents.rs"]
mod settled_rule_documents;
#[path = "support/settled_rule_graphs.rs"]
mod settled_rule_graphs;
#[path = "support/settled_rule_modelica.rs"]
mod settled_rule_modelica;
mod slew_rate_limits;
mod snapshot_length;
mod source_smallest_values;
mod stage_clock;
#[path = "support/stage_settled_state.rs"]
mod stage_frames;
mod stage_settled_state;
mod stage_zero_hold;
mod state_contract;
mod state_old_layout;
mod state_previous_time_layout;
mod time_table_period;
mod topology;
mod topology_boundary;
mod topology_boundary_corpus;
mod topology_content_bytes;
mod undeclared_parameters;
mod unused_boundary_input;
mod validate_diagnostic_list_bound;
mod variable_pulse_periods;
mod vendored_translation_units;

/// Every file Cargo would have discovered as a test target, keyed by its path under `tests/`
/// without the `.rs` (`name` for `tests/name.rs`, `name/main` for `tests/name/main.rs`).
fn discoverable_sources(tests: &Path) -> BTreeMap<String, String> {
    let mut sources = BTreeMap::new();
    for entry in fs::read_dir(tests).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let (key, file) = if path.is_dir() {
            (format!("{name}/main"), path.join("main.rs"))
        } else if let Some(stem) = name.strip_suffix(".rs") {
            (stem.to_owned(), path.clone())
        } else {
            continue;
        };
        if file.is_file() {
            sources.insert(key, fs::read_to_string(file).unwrap());
        }
    }
    sources
}

/// What is wrong with the layout: `manifest` is the package's `Cargo.toml` and `sources` the
/// discoverable files under `tests/`. A file must be exactly one `[[test]]` target or exactly one
/// module of a target, declared there without `#[path]` (a `#[path]` module is a helper).
fn layout_defects(manifest: &str, sources: &BTreeMap<String, String>) -> Vec<String> {
    let mut defects = Vec::new();
    if !manifest
        .lines()
        .any(|line| line.trim() == "autotests = false")
    {
        defects.push("Cargo.toml: autotests is not false, so Cargo builds every file alone".into());
    }
    let mut owners: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let targets = manifest.lines().filter_map(|line| {
        let path = line.trim().strip_prefix("path = \"tests/")?;
        path.strip_suffix(".rs\"")
    });
    for target in targets {
        owners
            .entry(target)
            .or_default()
            .push("a [[test]] target".into());
        let mut after_path_attribute = false;
        for line in sources.get(target).map_or("", String::as_str).lines() {
            let module = line
                .strip_prefix("mod ")
                .and_then(|rest| rest.strip_suffix(';'));
            if let Some(module) = module.filter(|_| !after_path_attribute) {
                owners
                    .entry(module)
                    .or_default()
                    .push(format!("a module of {target}"));
            }
            after_path_attribute = line.starts_with("#[path = ");
        }
    }
    for name in sources.keys() {
        match owners.get(name.as_str()) {
            None => defects.push(format!("tests/{name}.rs is never compiled")),
            Some(owner) if owner.len() > 1 => defects.push(format!(
                "tests/{name}.rs is compiled {} times: {}",
                owner.len(),
                owner.join(", ")
            )),
            Some(_) => {}
        }
    }
    defects
}

#[test]
fn every_test_file_is_compiled_into_exactly_one_binary() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = fs::read_to_string(manifest_dir.join("Cargo.toml")).unwrap();
    let sources = discoverable_sources(&manifest_dir.join("tests"));
    assert!(
        [
            "facade",
            "facade_allocation_census",
            "blob_goldens",
            "frame_purity"
        ]
        .iter()
        .all(|name| sources.contains_key(*name)),
        "the scan found the roots and a module, so it cannot pass vacuously: {:?}",
        sources.keys().collect::<Vec<_>>()
    );
    assert_eq!(
        layout_defects(&manifest, &sources),
        Vec::<String>::new(),
        "declare a new file as `mod <file>;` in tests/facade.rs (in \
         tests/facade_allocation_census.rs when it calls allocation_counter), or give it a \
         [[test]] target of its own in Cargo.toml, with the reason, when it is selected by name"
    );
}

#[test]
fn the_layout_check_refuses_an_orphan_a_double_build_and_discovery_left_on() {
    let manifest = "[package]\nautotests = false\n\n[[test]]\nname = \"root\"\n\
                    path = \"tests/root.rs\"\n\n[[test]]\nname = \"alone\"\n\
                    path = \"tests/alone.rs\"\n";
    let root = "#[path = \"support/helper.rs\"]\nmod helper;\nmod member;\n";
    let mut sources: BTreeMap<String, String> = ["root", "member", "alone"]
        .into_iter()
        .map(|name| (name.to_owned(), String::new()))
        .collect();
    sources.insert("root".into(), root.into());
    assert_eq!(
        layout_defects(manifest, &sources),
        Vec::<String>::new(),
        "positive control"
    );

    sources.insert("orphan".into(), String::new());
    sources.insert("nested/main".into(), String::new());
    sources.insert("root".into(), format!("{root}mod alone;\n"));
    assert_eq!(
        layout_defects(manifest, &sources),
        [
            "tests/alone.rs is compiled 2 times: a module of root, a [[test]] target",
            "tests/nested/main.rs is never compiled",
            "tests/orphan.rs is never compiled",
        ]
    );

    // A `#[path]` helper named like a top-level file does not compile that file.
    sources.insert("helper".into(), String::new());
    let defects = layout_defects(manifest, &sources);
    assert!(
        defects
            .iter()
            .any(|defect| defect == "tests/helper.rs is never compiled")
    );

    let discovered = manifest.replace("autotests = false\n", "");
    assert!(layout_defects(&discovered, &sources)[0].starts_with("Cargo.toml: autotests"));
}

#[path = "support/pulse_frames.rs"]
mod pulse_frames;

#[path = "support/divide_stage.rs"]
mod divide_stage;

#[path = "support/stage_epoch.rs"]
mod stage_epoch;

use state_old_layout::snapshot_bytes;
#[path = "support/catalog_modes.rs"]
mod catalog_modes;
#[path = "support/checked_retry.rs"]
mod checked_retry;
#[path = "support/event_continuation.rs"]
mod event_continuation;
#[path = "support/latch_continuation.rs"]
mod latch_continuation;
#[path = "support/negative_start.rs"]
mod negative_start;
#[path = "support/permuted_frames.rs"]
mod permuted_frames;
#[path = "support/stage_histories.rs"]
mod stage_histories;
#[path = "support/zero_hold.rs"]
mod zero_hold;

#[path = "support/public_observations.rs"]
mod observations;
