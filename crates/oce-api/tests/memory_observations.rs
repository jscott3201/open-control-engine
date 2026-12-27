//! Report the heap a loaded engine keeps, the heap one `RunSeed::fresh_engine` child adds beside
//! the program it shares with its seed, the heap of the graph a child gets when it is tuned, the
//! length of a durable state snapshot, the allocations of one capture, the heap of a checkpoint
//! and the length and cost of an exported program manifest, for the frame harness's five fixtures,
//! a program the size of an air handler, and a fault rule with four moving windows, the last with
//! and without a declared frame period, in each execution mode.
//!
//! Every figure is a count of requested heap bytes or allocations on the measuring thread, from
//! the counting allocator this binary already links. None is a time. The assertions hold
//! relations between the figures that follow from the facade's structure and the documented
//! snapshot layout; no measured number is pinned, so a figure can move with the code without
//! failing this test, and the printed lines are the observation `docs/benchmarks.md` records.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, EngineOptions, ExecutionMode, RunSeed, StatePortability};
use std::hint::black_box;

// The documented snapshot layout, written out from `docs/state-compatibility.md` rather than read
// from the codec; the facade's snapshot tests share it.
#[path = "support/snapshot_bytes.rs"]
mod snapshot_bytes;
use snapshot_bytes::{
    BODY_LENGTH_FIELD, HEADER_BYTES, IDENTITY_FIELD, TRAILER_BYTES, exported_manifest, identity,
    stamped_version,
};

#[path = "support/air_handler.rs"]
mod air_handler;

/// The magic every snapshot starts with (`docs/state-compatibility.md`).
const SNAPSHOT_MAGIC: &[u8; 8] = b"OCESTAT\0";
/// The magic every exported manifest starts with.
const EXPORT_MAGIC: &[u8; 8] = b"OCEPROG\0";
/// The byte cap of both, inclusive (`docs/state-compatibility.md`).
const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;

/// The figures of one fixture that the two execution modes are compared on.
struct Figures {
    /// Heap a constructed and loaded engine keeps, the returned report and model dropped.
    loaded: i64,
    /// Heap one child of a run seed adds beside the shared program.
    child: i64,
    /// Snapshot length, the same before and after a frame, and the length of the export.
    snapshot: usize,
    export: usize,
}

/// Run `make` under the counter and keep what it returns, so its heap stays live and counted.
fn retained<T>(make: impl FnOnce() -> T) -> (T, AllocationInfo) {
    let mut slot = None;
    let info = measure(|| slot = Some(make()));
    (slot.expect("the measured closure ran"), info)
}

fn load(bytes: &[u8], options: &EngineOptions) -> Engine {
    let mut engine = Engine::with_options(options.clone());
    let _ = engine.load_cxf(bytes).unwrap();
    engine
}

/// The body length the header carries, read as `EngineStateSnapshot::from_bytes` reads it.
fn header_body_length(bytes: &[u8]) -> usize {
    let field: [u8; 8] = bytes[BODY_LENGTH_FIELD].try_into().unwrap();
    usize::try_from(u64::from_le_bytes(field)).unwrap()
}

/// Check one snapshot or export against the documented frame and return its length.
fn documented_length(name: &str, magic: &[u8; 8], bytes: &[u8]) -> usize {
    assert_eq!(&bytes[..magic.len()], magic, "{name}");
    assert_eq!(
        bytes.len(),
        HEADER_BYTES + header_body_length(bytes) + TRAILER_BYTES,
        "{name}: a 30-byte header, the body the header counts and a 16-byte trailer"
    );
    assert!(bytes.len() <= MAX_SNAPSHOT_BYTES, "{name}");
    bytes.len()
}

/// Create and drop the children of `seed`, whose heap `seeded` counts, in several orders, and
/// return what one child adds. `loaded` counts an engine that loaded the same document alone.
fn observe_children(
    context: &str,
    seed: RunSeed,
    seeded: &AllocationInfo,
    loaded: &AllocationInfo,
) -> AllocationInfo {
    let kept = |info: &AllocationInfo| (info.bytes_current, info.count_current);
    let frees = |info: &AllocationInfo| (-info.bytes_current, -info.count_current);
    let new_child = || retained(|| seed.fresh_engine().unwrap());

    let (first, child) = new_child();
    // A child shares all that the seed holds, so it adds what a load keeps beyond a seed: a copy
    // of any part of the program would add that part again.
    assert_eq!(
        kept(&child),
        (
            loaded.bytes_current - seeded.bytes_current,
            loaded.count_current - seeded.count_current
        ),
        "{context}: a child adds its own run and nothing of the program"
    );
    let [second, third, fourth] = std::array::from_fn(|_| {
        let (engine, sibling) = new_child();
        assert_eq!(
            kept(&sibling),
            kept(&child),
            "{context}: every child of one seed adds the same heap"
        );
        engine
    });
    assert_eq!(
        frees(&measure(|| drop(second))),
        kept(&child),
        "{context}: dropping a child frees its heap and leaves its seed's and its siblings'"
    );
    let (fifth, sibling) = new_child();
    assert_eq!(
        kept(&sibling),
        kept(&child),
        "{context}: a child adds the same heap after a sibling is gone"
    );
    assert_eq!(
        frees(&measure(|| drop(seed))),
        (0, 0),
        "{context}: the children keep all that their seed held"
    );
    for engine in [first, fifth, third] {
        assert_eq!(
            frees(&measure(|| drop(engine))),
            kept(&child),
            "{context}: dropping a child frees the same heap in any order, its seed gone"
        );
    }
    assert_eq!(
        frees(&measure(|| drop(fourth))),
        (
            child.bytes_current + seeded.bytes_current,
            child.count_current + seeded.count_current
        ),
        "{context}: the last child frees the program with its own heap"
    );
    child
}

/// Tune one child of `seed`, whose heap `seeded` counts, and return the heap that adds to the
/// `child` it was: a graph of its own. `None` for a document with no parameter a host can set.
///
/// The edit sets a value the parameter already has. A resume detaches the graph for it all the
/// same, and no other heap can differ for the value's sake.
fn observe_tuning(
    context: &str,
    seed: RunSeed,
    seeded: &AllocationInfo,
    child: &AllocationInfo,
) -> Option<AllocationInfo> {
    let mut probe = seed.fresh_engine().unwrap();
    probe.halt().unwrap();
    let parameters = probe.params().to_vec().into_iter();
    let (path, value) = parameters
        .map(|(path, value, _)| (path, value))
        .find(|(path, value)| probe.set_param(path, value.clone()).is_ok())?;
    drop(probe);
    let tune = |engine: &mut Engine| {
        engine.halt().unwrap();
        engine.set_param(&path, value.clone()).unwrap();
        let _ = engine.resume().unwrap();
    };

    let mut tuned = seed.fresh_engine().unwrap();
    let graph = measure(|| tune(&mut tuned));
    assert!(
        graph.bytes_current > 0,
        "{context}: a tuned child holds a graph of its own"
    );
    let again = measure(|| tune(&mut tuned));
    assert_eq!(
        (again.bytes_current, again.count_current),
        (0, 0),
        "{context}: a second edit writes into that graph"
    );
    // A text value is counted, so this copy of it would outlive the engines below.
    drop(value);
    let unshared = -measure(|| drop(seed)).bytes_current;
    assert!(
        0 < unshared && unshared < seeded.bytes_current,
        "{context}: the seed's graph goes with it, the rest stays with the tuned child"
    );
    assert_eq!(
        -measure(|| drop(tuned)).bytes_current,
        child.bytes_current + graph.bytes_current + seeded.bytes_current - unshared,
        "{context}: the tuned child frees its own heap, its graph and what it still shared"
    );
    Some(graph)
}

fn observe(name: &str, bytes: &[u8], options: &EngineOptions) -> Figures {
    let mode = options.execution_mode;
    // Settle process-wide initialization on this fixture's load path before counting.
    drop(load(bytes, options));

    let (mut engine, empty) = retained(|| Engine::with_options(options.clone()));
    let delta = measure(|| {
        let _ = engine.load_cxf(bytes).unwrap();
    });
    drop(engine);
    let (engine, loaded) = retained(|| load(bytes, options));
    let (again, reload) = retained(|| load(bytes, options));
    drop(again);
    assert_eq!(
        (reload.bytes_current, reload.count_current),
        (loaded.bytes_current, loaded.count_current),
        "{name} {mode:?}: a second load keeps the same heap"
    );
    // A harness self-check, not a property of the engine: the two ways of counting a load agree,
    // which ties the loaded figure to the slot harness's load-only delta and fails if the warm-up
    // above stopped settling process-wide initialization.
    assert_eq!(
        empty.bytes_current + delta.bytes_current,
        loaded.bytes_current,
        "{name} {mode:?}: a load's retained delta is the loaded heap less the empty engine's"
    );
    drop(engine);

    let context = format!("{name} {mode:?}");
    let new_seed = || {
        load(bytes, options)
            .into_run_seed()
            .unwrap_or_else(|(_, error)| panic!("{context}: {error}"))
    };
    let (seed, seeded) = retained(new_seed);
    let child = observe_children(&context, seed, &seeded, &loaded);
    let graph = observe_tuning(&context, new_seed(), &seeded, &child);
    let graph = graph.map_or("none".to_owned(), |graph| graph.bytes_current.to_string());

    let (mut engine, observations) = super::setup(bytes, options);
    let before = engine.state_snapshot().unwrap();
    let snapshot_before = documented_length(name, SNAPSHOT_MAGIC, before.as_bytes());
    let pairs: Vec<_> = observations
        .iter()
        .map(|(path, value)| (path.as_str(), value.clone()))
        .collect();
    let first_frame = measure(|| {
        let plan = engine.prepare_frame(0.0, &pairs).unwrap();
        drop(engine.execute_frame(plan).unwrap());
    });
    assert_eq!(
        (first_frame.bytes_current, first_frame.count_current),
        (0, 0),
        "{name} {mode:?}: the load reserves what a named frame keeps, so the loaded heap holds"
    );
    let capture = measure(|| {
        black_box(engine.state_snapshot().unwrap());
    });
    let repeat = measure(|| {
        black_box(engine.state_snapshot().unwrap());
    });
    assert_eq!(
        repeat, capture,
        "{name} {mode:?}: a capture neither changes the engine nor its own cost"
    );
    assert_eq!(
        (capture.bytes_current, capture.count_current),
        (0, 0),
        "{name} {mode:?}: a dropped snapshot leaves no allocation behind"
    );
    // `state_snapshot` is the first two of these in one call. The others are what a host does that
    // keeps its checkpoint and its buffer.
    let (mut kept, buffers) = retained(|| engine.checkpoint().unwrap());
    let encoding = measure(|| {
        black_box(kept.to_snapshot().unwrap());
    });
    assert_eq!(
        (
            buffers.count_total + encoding.count_total,
            buffers.bytes_total + encoding.bytes_total
        ),
        (capture.count_total, capture.bytes_total),
        "{name} {mode:?}: a snapshot costs one checkpoint and its encoding"
    );
    assert_eq!(
        measure(|| engine.checkpoint_into(&mut kept).unwrap()),
        AllocationInfo::default(),
        "{name} {mode:?}: a capture into a kept checkpoint allocates nothing"
    );
    let mut buffer = vec![0; engine.state_snapshot_len().unwrap()];
    assert_eq!(
        measure(|| {
            assert_eq!(kept.write_snapshot(&mut buffer).unwrap(), buffer.len());
        }),
        AllocationInfo::default(),
        "{name} {mode:?}: writing it into a kept buffer allocates nothing"
    );
    assert_eq!(
        -measure(|| drop(kept)).bytes_current,
        buffers.bytes_current,
        "{name} {mode:?}: a checkpoint keeps its two buffers and nothing of the engine"
    );
    let (after, held) = retained(|| engine.state_snapshot().unwrap());
    let snapshot = documented_length(name, SNAPSHOT_MAGIC, after.as_bytes());
    assert_eq!(after.as_bytes(), buffer, "{name} {mode:?}: one moment");
    assert_eq!(
        snapshot, snapshot_before,
        "{name} {mode:?}: the first frame leaves the length alone"
    );
    assert!(
        usize::try_from(held.bytes_current).unwrap() >= snapshot,
        "{name} {mode:?}: a held snapshot owns a copy of its bytes"
    );
    let mut manifest = None;
    let exporting = measure(|| manifest = Some(engine.program_manifest().unwrap()));
    let manifest = manifest.unwrap();
    let export = documented_length(name, EXPORT_MAGIC, manifest.as_bytes());
    let canonical = &manifest.as_bytes()[exported_manifest(manifest.as_bytes())];
    assert_eq!(
        after.as_bytes()[IDENTITY_FIELD],
        identity(1, stamped_version(after.as_bytes()), canonical),
        "{name} {mode:?}: the snapshot names the program its engine exports"
    );
    let target_bound = matches!(after.portability(), StatePortability::TargetBound { .. });
    assert_eq!(
        target_bound,
        matches!(before.portability(), StatePortability::TargetBound { .. }),
        "{name} {mode:?}"
    );

    println!(
        "memory {name} {mode:?} {}/{} debug_assertions={} handle={} empty={} loaded={}/{} \
         load_peak={} seed={} child={}/{} tuned_program={graph} snapshot={snapshot} \
         target_bound={target_bound} capture={}/{}B capture_peak={} held={}/{} \
         checkpoint={}/{} export={export} exporting={}/{}B exporting_peak={} export_held={}/{}",
        std::env::consts::ARCH,
        std::env::consts::OS,
        cfg!(debug_assertions),
        size_of::<Engine>(),
        empty.bytes_current,
        loaded.bytes_current,
        loaded.count_current,
        loaded.bytes_max,
        seeded.bytes_current,
        child.bytes_current,
        child.count_current,
        capture.count_total,
        capture.bytes_total,
        capture.bytes_max,
        held.bytes_current,
        held.count_current,
        buffers.bytes_current,
        buffers.count_current,
        exporting.count_total,
        exporting.bytes_total,
        exporting.bytes_max,
        exporting.bytes_current,
        exporting.count_current,
    );
    Figures {
        loaded: loaded.bytes_current,
        child: child.bytes_current,
        snapshot,
        export,
    }
}

#[test]
fn engine_child_and_snapshot_bytes_keep_their_structural_relations() {
    let positive = measure(|| {
        black_box(vec![0_u8; 1024]);
    });
    assert_eq!((positive.count_total, positive.bytes_total), (1, 1024));
    let air_handler = air_handler::document();
    let cases = super::CASES
        .iter()
        .map(|&(name, bytes, _, _)| (name, bytes));
    for (name, bytes) in cases.chain([("air handler", air_handler.as_slice())]) {
        observe_both_modes(name, bytes, None);
    }
}

#[test]
fn a_declared_period_takes_memory_from_a_windowed_rule_and_nothing_else() {
    let (bytes, step) = super::WINDOWED_RULE;
    let undeclared = observe_both_modes("windowed rule", bytes, None);
    let declared = observe_both_modes("windowed rule, declared", bytes, Some(step));
    for (undeclared, declared) in undeclared.iter().zip(&declared) {
        // The names, the wires and the orders are the same, and so is the export's length.
        assert_eq!(undeclared.export, declared.export);
        // The windows are state words, which a snapshot spells and an engine holds.
        let less = undeclared.snapshot - declared.snapshot;
        assert!(less > 0 && less.is_multiple_of(8), "{less}");
        for (undeclared, declared) in [
            (undeclared.loaded, declared.loaded),
            (undeclared.child, declared.child),
        ] {
            let saved = undeclared - declared;
            assert!(saved >= i64::try_from(less).unwrap(), "{saved} of {less}");
        }
    }
}

/// The figures of one document in Reference and in Checked execution.
fn observe_both_modes(name: &str, bytes: &[u8], frame_period: Option<f64>) -> [Figures; 2] {
    let [reference, checked] = [ExecutionMode::Reference, ExecutionMode::Checked]
        .map(|mode| observe(name, bytes, &super::options(mode, frame_period)));
    assert_eq!(
        (reference.snapshot, reference.export),
        (checked.snapshot, checked.export),
        "{name}: neither the snapshot nor the export carries the execution mode"
    );
    assert!(
        checked.loaded > reference.loaded && checked.child > reference.child,
        "{name}: Checked also keeps its candidate workspace"
    );
    [reference, checked]
}
