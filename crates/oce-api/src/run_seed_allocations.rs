//! Retained seed heap and one child's incremental peak, measured separately.

use std::sync::Arc;

use crate::{Engine, ExecutionMode, Value};
use allocation_counter::measure;

#[path = "../tests/support/moving_mean.rs"]
mod moving_mean;
use moving_mean::moving_mean_document;

fn edit(engine: &mut Engine, window: i64) {
    engine.halt().unwrap();
    engine
        .set_param("http://example.org#M.mean0.n", Value::Integer(window - 1))
        .unwrap();
    let _ = engine.resume().unwrap();
}

#[allow(
    clippy::print_stdout,
    reason = "report measured heap bytes for the PR census"
)]
fn census(mode: ExecutionMode, windows: &[i64]) -> (i64, u64) {
    let document = moving_mean_document(windows);
    let load_engine = || {
        let mut engine = Engine::with_execution_mode(mode);
        let _ = engine.load_cxf(&document).unwrap();
        engine
    };
    // Warm process-wide initialization, then measure a rebuild without detachment.
    let mut unique = load_engine();
    let rebuild = measure(|| edit(&mut unique, windows[0]));
    drop(unique);

    // Independent ownership oracle: move only the allowed heap owners from a
    // separate load, preserving capacities and counting shared allocations once.
    // Inline mode and policies have no heap cost. Never call seed code here.
    let mut parts = None;
    let allowed = measure(|| {
        let engine = load_engine();
        parts = Some((
            engine.model,
            engine.schedule,
            engine.io,
            engine.model_id,
            engine.semantic_warnings,
            engine.program,
        ));
    });
    drop(parts);
    let mut retained = None;
    let load = measure(|| {
        retained = Some(
            load_engine()
                .into_run_seed()
                .unwrap_or_else(|(_, err)| panic!("{err}")),
        );
    });
    assert_eq!(
        load.bytes_current, allowed.bytes_current,
        "seed retained heap differs from allowed load parts"
    );
    let seed = retained.unwrap();
    let mut copy = None;
    let graph = measure(|| copy = Some(Arc::new((*seed.model).clone())));
    drop(copy);
    let mut initial = None;
    let live = measure(|| initial = Some(seed.fresh_engine().unwrap()));
    drop(initial);
    let child = measure(|| {
        let mut engine = seed.fresh_engine().unwrap();
        assert!(Arc::ptr_eq(&engine.model, &seed.model));
        edit(&mut engine, windows[0]);
        assert!(!Arc::ptr_eq(&engine.model, &seed.model));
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
    // The detached graph remains live across the same rebuild as the unique
    // owner. Account for the original child's live heap before that rebuild.
    let floor =
        u64::try_from(live.bytes_current + graph.bytes_current).unwrap() + rebuild.bytes_max;
    assert!(
        child.bytes_max >= floor,
        "child {child:?}, floor {floor}, graph {graph:?}"
    );
    println!(
        "{mode:?} leaves={} n={} load_peak={} S={} C={} graph={} floor={floor}",
        windows.len(),
        windows[0],
        load.bytes_max,
        load.bytes_current,
        child.bytes_max,
        graph.bytes_current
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
