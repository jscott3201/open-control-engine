//! Report cold-load heap, first accepted slot frame and warmed steady-input throughput.
//! Run each mode in a separate process; no assertion depends on elapsed time.

use allocation_counter::measure;
use oce_api::{Engine, EngineOptions, ExecutionMode, Value};
use std::hint::black_box;
use std::time::Instant;

#[path = "support/blob_corpus.rs"]
mod blob_corpus;
#[path = "../../oce-graph/tests/support/frame_schedule.rs"]
mod frame_schedule;
#[allow(
    dead_code,
    reason = "only the single-block document builder is used here"
)]
#[path = "support/parameter_documents.rs"]
mod parameter_documents;
#[path = "support/warning_document.rs"]
mod warning_document;

fn history(class: &str, inputs: &[(&str, &str)], param: &str, value: &str) -> Vec<u8> {
    use parameter_documents::{Shape, document};
    document(
        &Shape {
            class,
            inputs,
            output: ("y", "Real"),
        },
        &[parameter_documents::value(param, value)],
        &[],
    )
    .into_bytes()
}

fn observe(mode: ExecutionMode, name: &str, bytes: &[u8], batch: usize, warnings: Option<bool>) {
    observe_with(&super::options(mode, None), name, bytes, batch, warnings);
}

fn observe_with(
    options: &EngineOptions,
    name: &str,
    bytes: &[u8],
    batch: usize,
    warnings: Option<bool>,
) {
    let mode = options.execution_mode;
    let mut engine = Engine::with_options(options.clone());
    let load = measure(|| {
        let _ = engine.load_cxf(bytes).unwrap();
    });
    let slots = engine.frame_slots().unwrap();
    let values: Vec<_> = slots
        .inputs()
        .iter()
        .enumerate()
        .map(|(i, d)| {
            if let Some(emit) = warnings {
                Value::Boolean(!emit)
            } else {
                frame_schedule::input_value(d.value_type, d.min.as_ref(), d.max.as_ref(), i, 0)
            }
        })
        .collect();

    let start = Instant::now();
    let first = engine.execute_slots(&slots, 0.0, &values).unwrap();
    let first_ns = start.elapsed().as_nanos();
    assert_eq!(first.sequence(), 1);
    if let Some(emit) = warnings {
        assert_eq!(first.diagnostics().len(), if emit { 4 } else { 0 });
    }
    for _ in 0..64 {
        black_box(engine.execute_slots(&slots, 0.0, &values).unwrap());
    }
    let warm = measure(|| {
        black_box(engine.execute_slots(&slots, 0.0, &values).unwrap());
    });
    let mut samples = [0; 5];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..batch {
            black_box(engine.execute_slots(&slots, 0.0, &values).unwrap());
        }
        *sample = start.elapsed().as_nanos() / batch as u128;
    }
    println!(
        "slot cost {name} {mode:?} words={} retained={} peak={} warm_peak={} first={first_ns} batch={batch} ns/frame={samples:?}",
        oce_graph::blob::decode(&engine.compile_blob().unwrap().bytes)
            .unwrap()
            .state
            .words
            .len(),
        load.bytes_current,
        load.bytes_max,
        warm.bytes_max
    );
}

fn corpus(mode: ExecutionMode) {
    assert_eq!(blob_corpus::FIXTURES.len(), 46);
    for &name in blob_corpus::FIXTURES {
        observe(mode, name, &blob_corpus::fixture_bytes(name), 2048, None);
    }
}

fn stress(mode: ExecutionMode) {
    let ring = history(
        "CDL.Reals.MovingAverage",
        &[("u", "Real")],
        "delta",
        "65536.0",
    );
    let arena = history(
        "CDL.Discrete.TriggeredMovingMean",
        &[("u", "Real"), ("trigger", "Boolean")],
        "n",
        "4194300",
    );
    observe(mode, "maximum_window", &ring, 128, None);
    observe(mode, "full_arena", &arena, 64, None);
    let warnings = warning_document::assertions_with_shared_message(1024);
    observe(mode, "quiet", &warnings, 2048, Some(false));
    observe(mode, "four_warnings", &warnings, 2048, Some(true));
}

/// One fault rule without a declared frame period and with the step it runs at.
fn windowed_rule(mode: ExecutionMode) {
    let (bytes, step) = super::WINDOWED_RULE;
    // Settle process-wide initialization, so that the retained bytes of the two compare.
    drop(super::setup(bytes, &super::options(mode, None)));
    for (name, frame_period) in [
        ("windowed_rule", None),
        ("windowed_rule_declared", Some(step)),
    ] {
        let options = super::options(mode, frame_period);
        observe_with(&options, name, bytes, 2048, None);
    }
}

#[test]
#[ignore = "release latency and peak allocation observation"]
fn reference_corpus() {
    corpus(ExecutionMode::Reference);
}

#[test]
#[ignore = "release latency and peak allocation observation"]
fn checked_corpus() {
    corpus(ExecutionMode::Checked);
}

#[test]
#[ignore = "release latency and peak allocation observation"]
fn reference_stress() {
    stress(ExecutionMode::Reference);
}

#[test]
#[ignore = "release latency and peak allocation observation"]
fn checked_stress() {
    stress(ExecutionMode::Checked);
}

#[test]
#[ignore = "release latency and peak allocation observation"]
fn reference_windowed_rule() {
    windowed_rule(ExecutionMode::Reference);
}

#[test]
#[ignore = "release latency and peak allocation observation"]
fn checked_windowed_rule() {
    windowed_rule(ExecutionMode::Checked);
}

// Isolate the two groups copied by Candidate::execute, using the actual decoded
// shapes. These independent loops are scale controls, not additive tick costs.
fn copy_cost(name: &str, bytes: &[u8], batch: usize) {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(bytes).unwrap();
    let blob = engine.compile_blob().unwrap();
    drop(engine);
    let state = oce_graph::blob::decode(&blob.bytes).unwrap().state;
    let mut target = state.clone();
    let mut arenas = [0; 5];
    let mut workspace = [0; 5];
    for (arena_ns, workspace_ns) in arenas.iter_mut().zip(&mut workspace) {
        let start = Instant::now();
        for _ in 0..batch {
            let dst = black_box(&mut target);
            dst.values.clone_from(&state.values);
            dst.words.clone_from(&state.words);
        }
        *arena_ns = start.elapsed().as_nanos() / batch as u128;
        let start = Instant::now();
        for _ in 0..batch {
            let dst = black_box(&mut target);
            dst.scratch.clone_from_slice(&state.scratch);
            dst.shadow_scratch.clone_from_slice(&state.shadow_scratch);
            dst.shadow_w.copy_from_slice(&state.shadow_w);
            dst.shadow_s.copy_from_slice(&state.shadow_s);
            dst.shadow_i.copy_from_slice(&state.shadow_i);
        }
        *workspace_ns = start.elapsed().as_nanos() / batch as u128;
    }
    let arena_bytes = size_of_val(state.values.as_slice()) + size_of_val(state.words.as_slice());
    let workspace_bytes = size_of_val(state.scratch.as_slice())
        + size_of_val(state.shadow_scratch.as_slice())
        + state.shadow_w.len()
        + state.shadow_s.len()
        + state.shadow_i.len();
    println!(
        "copy cost {name} arrays={arena_bytes} workspace={workspace_bytes} array_ns={arenas:?} workspace_ns={workspace:?}"
    );
}

#[test]
#[ignore = "release copy-only observation"]
fn isolated_candidate_copies() {
    for &(name, bytes, _, _) in super::CASES {
        copy_cost(name, bytes, 2048);
    }
    let largest = "multizone_vav_relief_fan_group";
    copy_cost(largest, &blob_corpus::fixture_bytes(largest), 2048);
    let ring = history(
        "CDL.Reals.MovingAverage",
        &[("u", "Real")],
        "delta",
        "65536.0",
    );
    copy_cost("maximum_window", &ring, 128);
    let arena = history(
        "CDL.Discrete.TriggeredMovingMean",
        &[("u", "Real"), ("trigger", "Boolean")],
        "n",
        "4194300",
    );
    copy_cost("full_arena", &arena, 64);
}
