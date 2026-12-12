//! Retained seed heap and one child's incremental peak, measured separately.

use crate::hostile_load_bounds::moving_mean_document;
use allocation_counter::measure;
use oce_api::{Engine, ExecutionMode, Value};

#[allow(
    clippy::print_stdout,
    reason = "report measured heap bytes for the PR census"
)]
fn census(mode: ExecutionMode, windows: &[i64]) -> (i64, u64) {
    let document = moving_mean_document(windows);
    // Keep one-time process-wide registry initialization out of the seed's ownership.
    Engine::with_execution_mode(mode)
        .load_cxf(&document)
        .unwrap();
    let mut retained = None;
    let load = measure(|| {
        let mut engine = Engine::with_execution_mode(mode);
        engine.load_cxf(&document).unwrap();
        retained = Some(
            engine
                .into_run_seed()
                .unwrap_or_else(|(_, err)| panic!("{err}")),
        );
    });
    let seed = retained.unwrap();
    let child = measure(|| {
        let mut engine = seed.fresh_engine().unwrap();
        engine.halt().unwrap();
        engine
            .set_param(
                "http://example.org#M.mean0.n",
                Value::Integer(windows[0] - 1),
            )
            .unwrap();
        engine.resume().unwrap();
        for t in [0.0, 1.0] {
            let plan = engine
                .prepare_frame(
                    t,
                    &[
                        ("http://example.org#M.u", Value::Real(t)),
                        ("http://example.org#M.trigger", Value::Boolean(t > 0.0)),
                    ],
                )
                .unwrap();
            engine.execute_frame(plan).unwrap();
        }
    });
    assert_eq!(child.bytes_current, 0);
    println!(
        "{mode:?} leaves={} n={} load_peak={} S={} C={}",
        windows.len(),
        windows[0],
        load.bytes_max,
        load.bytes_current,
        child.bytes_max
    );
    (load.bytes_current, child.bytes_max)
}

#[test]
fn retained_heap_scales_with_graph_but_not_state_and_rebuild_overlaps_live_state() {
    for mode in [ExecutionMode::Reference, ExecutionMode::Checked] {
        let (small, _) = census(mode, &[8]);
        let (large, _) = census(mode, &[512; 512]);
        let (wide, peak) = census(mode, &[(1 << 22) - 4]);
        assert!(small > 0 && large > small * 100);
        assert!(wide.abs_diff(small) < 1024);
        assert!(peak >= 8 * ((1 << 23) - 1));
    }
}
