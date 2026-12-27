//! Structural allocation budget plus non-gating latency observations, on one synchronous thread.
//! Time is measured only for reporting; neither execution nor assertions depend on elapsed time.
//! These synthetic constant inputs are benchmark data, not a host default/quality policy.
#![allow(clippy::print_stdout)]

use allocation_counter::measure;
use oce_api::{AssertEvent, ConnectorId, Engine, EngineOptions, ExecutionMode, FramePeriod, Value};
use std::hint::black_box;
use std::time::Instant;

mod checkpoint_observations;
mod memory_observations;
mod slot_cost_observations;

const CASES: &[(&str, &[u8], usize, usize)] = &[
    (
        "arithmetic",
        include_bytes!("fixtures/legacy_frame_add.jsonld"),
        1,
        0,
    ),
    ("delay", include_bytes!("fixtures/frame_delay.jsonld"), 1, 0),
    (
        "feedback",
        include_bytes!("fixtures/frame_pre.jsonld"),
        2,
        0,
    ),
    (
        "controller",
        include_bytes!("../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld"),
        10,
        0,
    ),
    (
        "assertion",
        include_bytes!("fixtures/assertion_model.jsonld"),
        0,
        1,
    ),
];

/// A published fault rule with four moving windows, one of 120 s and three of 900 s, and the step
/// in seconds that its library runs it at. The harnesses observe it with that step declared as the
/// frame period and without a period.
const WINDOWED_RULE: (&[u8], f64) = (
    include_bytes!("fixtures/library_rules/AHU-0022/graph.cxf.jsonld"),
    30.0,
);

fn options(mode: ExecutionMode, frame_period: Option<f64>) -> EngineOptions {
    let mut options = EngineOptions::default();
    options.execution_mode = mode;
    options.frame_period =
        frame_period.map(|seconds| FramePeriod::from_seconds(seconds).expect("a legal period"));
    options
}

fn setup(bytes: &[u8], options: &EngineOptions) -> (Engine, Vec<(String, Value)>) {
    let mut engine = Engine::with_options(options.clone());
    let _ = engine.load_cxf(bytes).unwrap();
    let observations = engine
        .input_definitions()
        .unwrap()
        .into_iter()
        .map(|d| {
            let value = d.min.unwrap_or_else(|| d.value_type.zero_value());
            (d.path, value)
        })
        .collect();
    (engine, observations)
}

#[test]
fn allocation_cost_is_only_prepared_targets_boundary_results_and_emitted_warnings() {
    named_frame_allocations(ExecutionMode::Reference);
    named_frame_allocations(ExecutionMode::Checked);
}

fn named_frame_allocations(mode: ExecutionMode) {
    let positive = measure(|| {
        black_box(vec![0_u8; 1024]);
    });
    assert_eq!(positive.count_total, 1);
    assert_eq!(positive.bytes_total, 1024);
    for &(name, bytes, output_count, warning_count) in CASES {
        let (mut engine, observations) = setup(bytes, &options(mode, None));
        let pairs: Vec<_> = observations
            .iter()
            .map(|(p, v)| (p.as_str(), v.clone()))
            .collect();
        let inputs = pairs.len();
        let targets = engine.topology().external_inputs.len();
        let plan = engine.prepare_frame(0.0, &pairs).unwrap();
        let sample = engine.execute_frame(plan).unwrap();
        assert_eq!(sample.outputs().len(), output_count);
        assert_eq!(sample.diagnostics().len(), warning_count);
        let output_bytes = output_count * size_of::<(String, Value)>()
            + sample.outputs().iter().map(|(p, _)| p.len()).sum::<usize>();
        let input_bytes = inputs * size_of::<(String, Value)>()
            + sample.inputs().iter().map(|(p, _)| p.len()).sum::<usize>();
        // Current fixtures emit at most one warning: Vec's initial non-ZST capacity is four.
        let diagnostic_bytes = if warning_count == 0 {
            0
        } else {
            4 * size_of::<AssertEvent>() + "CDL.Utilities.Assert".len() + "freezestat tripped".len()
        };
        let preparation_count = if inputs == 0 { 0 } else { inputs + 2 };
        let preparation_bytes = inputs
            * (size_of::<Option<&Value>>() + size_of::<(Vec<ConnectorId>, Value)>())
            + targets * size_of::<ConnectorId>();
        let commit_count = inputs
            + usize::from(inputs != 0)
            + output_count
            + usize::from(output_count != 0)
            + 3 * warning_count;
        let repetitions = 128;
        let census = measure(|| {
            for _ in 0..repetitions {
                let plan = engine.prepare_frame(0.0, &pairs).unwrap();
                black_box(engine.execute_frame(plan).unwrap());
            }
        });
        assert_eq!(
            census.count_total,
            (preparation_count + commit_count) as u64 * repetitions,
            "{name} {mode:?}"
        );
        assert_eq!(
            census.bytes_total,
            (preparation_bytes + input_bytes + output_bytes + diagnostic_bytes) as u64
                * repetitions,
            "{name} {mode:?}"
        );
        assert_eq!(
            census.count_current, 0,
            "{name} {mode:?}: no retained temporary allocation"
        );
        assert_eq!(
            census.bytes_current, 0,
            "{name} {mode:?}: no retained temporary bytes"
        );
        println!(
            "frame allocation {name} {mode:?}: N={inputs} T={targets} B={output_count} D={warning_count} prepare={preparation_count}/{preparation_bytes}B commit={commit_count}/{}B repetitions={repetitions}",
            input_bytes + output_bytes + diagnostic_bytes
        );
    }
}

#[test]
fn report_frame_latency_without_a_flaky_ratio_threshold() {
    report_frame_latency(ExecutionMode::Reference);
}

#[test]
fn report_checked_frame_latency_without_a_flaky_ratio_threshold() {
    report_frame_latency(ExecutionMode::Checked);
}

fn report_frame_latency(mode: ExecutionMode) {
    const BATCH: usize = 2048;
    const SAMPLES: usize = 5;
    for &(name, bytes, _, _) in CASES {
        let (mut native, observations) = setup(bytes, &options(mode, None));
        let pairs: Vec<_> = observations
            .iter()
            .map(|(p, v)| (p.as_str(), v.clone()))
            .collect();
        for _ in 0..64 {
            let frame = native.prepare_frame(0.0, &pairs).unwrap();
            black_box(native.execute_frame(frame).unwrap());
        }
        let mut commit_samples = Vec::new();
        let mut complete_samples = Vec::new();
        for _ in 0..SAMPLES {
            // Preparation and outer batch allocation excluded from commit-only; moved plans and
            // result destruction included. No comparison with removed execution profiles.
            let plans: Vec<_> = (0..BATCH)
                .map(|_| native.prepare_frame(0.0, &pairs).unwrap())
                .collect();
            let commit = |native: &mut Engine| {
                let start = Instant::now();
                for plan in plans {
                    black_box(native.execute_frame(plan).unwrap());
                }
                start.elapsed().as_nanos() / BATCH as u128
            };
            commit_samples.push(commit(&mut native));
            let start = Instant::now();
            for _ in 0..BATCH {
                let plan = native.prepare_frame(0.0, &pairs).unwrap();
                black_box(native.execute_frame(plan).unwrap());
            }
            complete_samples.push(start.elapsed().as_nanos() / BATCH as u128);
        }
        println!(
            "frame latency {name} {mode:?} {}/{} debug_assertions={} warmup=64 batch={BATCH} samples={SAMPLES} ns/op commit={commit_samples:?} prepare+commit={complete_samples:?}",
            std::env::consts::ARCH,
            std::env::consts::OS,
            cfg!(debug_assertions)
        );
    }
}
