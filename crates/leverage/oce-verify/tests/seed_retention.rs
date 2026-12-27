//! Design-time mutant retention census. Requested heap, not resident memory.

#[path = "../../../oce-api/tests/support/moving_mean.rs"]
mod moving_mean;
mod support;

use allocation_counter::measure;
use moving_mean::moving_mean_document;
use oce_api::{Engine, ExecutionMode};

fn load(bytes: &[u8]) -> Engine {
    let mut engine = Engine::with_execution_mode(ExecutionMode::Reference);
    let _ = engine.load_cxf(bytes).unwrap();
    engine
}

#[allow(clippy::print_stdout, reason = "report the design-time heap census")]
fn census(name: &str, documents: &[&[u8]]) -> i64 {
    let bytes: usize = documents.iter().map(|doc| doc.len()).sum();
    assert!(bytes <= 64 << 20);
    let reload = measure(|| {
        for doc in documents {
            drop(load(doc));
        }
    });
    assert_eq!(reload.bytes_current, 0);
    // Preallocate the handles: count just the heap each seed owns, as in oce-api.
    let mut seeds = Vec::with_capacity(documents.len());
    let retained = measure(|| {
        for doc in documents {
            seeds.push(
                load(doc)
                    .into_run_seed()
                    .unwrap_or_else(|(_, e)| panic!("{e}")),
            );
        }
    });
    println!(
        "{name} count={} bytes={bytes} reload_peak={} retained={} peak={}",
        seeds.len(),
        reload.bytes_max,
        retained.bytes_current,
        retained.bytes_max
    );
    retained.bytes_current
}

#[test]
#[ignore = "design-time measurement; run explicitly with --nocapture"]
fn mutant_input_allowance_does_not_bound_the_retained_heap() {
    drop(load(&support::subject("signals")));
    let corpus: Vec<_> = support::LIBRARY_RULES
        .into_iter()
        .flat_map(support::library_mutants)
        .chain(support::ahu_mutants())
        .collect();
    census(
        "corpus",
        &corpus
            .iter()
            .map(|(_, bytes)| bytes.as_slice())
            .collect::<Vec<_>>(),
    );
    let small = moving_mean_document(&[8]);
    let wide = moving_mean_document(&[(1 << 22) - 4]);
    let tiny = census("small", &[&small]);
    assert!(tiny.abs_diff(census("wide", &[&wide])) < 1024);
    census("wide bank", &[wide.as_slice(); 256]);
    let graph = moving_mean_document(&[512; 512]);
    census("large", &[&graph]);
    let packed = moving_mean_document(&[8; 180]);
    let single = census("packed", &[&packed]);
    let aggregate = census("packed bank", &[packed.as_slice(); 256]);
    assert_eq!(aggregate, single * 256);
    assert!(aggregate > 64 << 20);
}
