//! What each `@graph` node costs a CXF read, in requested bytes and never in elapsed time
//! (issue #808; `TESTING.md`: cost is asserted with deterministic measures).
//!
//! The reader held three copies of every node: the parsed document, a working clone `@context`
//! expansion made, and another clone lowering made, each node a `Node` of 1,120 bytes whatever it
//! wrote, the parse's array of them grown by doubling. Measured on the base (`21ef42eb`), 10,000,
//! 20,000 and 40,000 nodes of the issue's shape `{"@id":"n<i>"}` read at a peak of 31.8, 63.7 and
//! 127.3 MB, 3,184 bytes a node (refused at expansion, so with two copies), and `{}` nodes at
//! 3,287 bytes a node, 1,095 times their bytes: an 8 MiB document of them would have peaked at
//! about 7.8 GB (computed). Now the read expands and lowers the parsed document in place, and a
//! node is 496 bytes (its seven value and term members and four strings most nodes do not write
//! are boxed, and the keys no field models cost it and each reference it holds a pointer; 672
//! before issue #875), so a read's peak is its parse: the node array while it grows. A document lists at most `oce_cxf::MAX_DOCUMENT_NODES` (65,536)
//! nodes, counted before any is built.
//!
//! Measured with `allocation-counter`, whose counters are local to the measuring thread. The
//! ceilings have headroom over what was measured (in brackets, with what the same document cost
//! on the base); a ceiling sits below what one copy of the nodes more would cost.

#![allow(clippy::print_stdout)] // What a test measured is the example the published row gives.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, OcError};
use oce_cxf::{CxfError, MAX_DOCUMENT_NODES, ResolveOptions, import_cxf, parse_document};
use oce_diag::DiagCode;

use crate::cxf_minted_array_cost::MODEL;

const CONTEXT: &str = r#""@context":{"S231":"http://data.ashrae.org/S231#"}"#;

/// The `@graph` nodes of [`MODEL`], the minimal loop.
const MODEL_NODES: usize = 23;

// The figures the tests below hold, which the ingest-bounds row of `docs/host-responsibilities.md`
// publishes (issue #1471). Every `u64` constant of this file is one of them, written as a plain
// number: `scripts/docs/test_check_links.py`, in the `docs` job of every pull request, reads them
// here and holds the row to them, so a figure changes in both places or the check fails. The row
// gives what was measured beside each as a dated example; `cargo nextest run -p oce-api --test
// facade_allocation_census --success-output final -E 'test(cxf_node_cost::)'` prints it again.

/// What the parse holds one node in, whatever the node writes.
const NODE_BYTES: u64 = 496;

/// The room the parse's node array holds at most while it grows to the budget: room for 32,768
/// nodes and for 65,536 at once.
const NODE_ARRAY_PEAK: u64 = 48_758_784;
const _: () = assert!(
    NODE_ARRAY_PEAK == (MAX_DOCUMENT_NODES as u64 / 2 + MAX_DOCUMENT_NODES as u64) * NODE_BYTES
);

/// The read's peak a node for a node that nothing references: `{}`, or only an `@id`, relative
/// or absolute.
const BARE_NODE_CEILING: u64 = 1_260;

/// The read's peak a node for `AddParameter` blocks of four nodes.
const BLOCK_NODE_CEILING: u64 = 1_520;

/// The same with a `unit`, a `quantity`, a `min` and a `max` on each port.
const ATTRIBUTED_BLOCK_NODE_CEILING: u64 = 1_660;

/// What the facade's load peaks at above the reader's.
const LOAD_ABOVE_READ_CEILING: u64 = 65_536;

/// The read's peak for a document of the budget that loads: the node array and 1 MiB.
const BUDGET_READ_CEILING: u64 = 49_807_360;
const _: () = assert!(BUDGET_READ_CEILING == NODE_ARRAY_PEAK + 1_024 * 1_024);

/// The read's peak for a budget of `{}` nodes, each refused: the nodes and 22 MiB of refusals.
const EMPTY_BUDGET_READ_CEILING: u64 = 55_574_528;
const _: () = assert!(
    EMPTY_BUDGET_READ_CEILING == MAX_DOCUMENT_NODES as u64 * NODE_BYTES + 22 * 1_024 * 1_024
);

/// What a document past the budget costs, whatever its size.
const REFUSAL_CEILING: u64 = 1_024;

/// The issue's shape: `n` nodes `{"@id":"n<i>"}`, which expansion refuses as relative.
fn relative_ids(n: usize) -> Vec<u8> {
    let nodes: Vec<String> = (0..n).map(|i| format!(r#"{{"@id":"n{i}"}}"#)).collect();
    format!(r#"{{{CONTEXT},"@graph":[{}]}}"#, nodes.join(",")).into_bytes()
}

/// `n` nodes `{}`, the fewest bytes a node can take, which the reader refuses for their missing
/// `@id` once it has built them.
fn empty_nodes(n: usize) -> Vec<u8> {
    format!(r#"{{{CONTEXT},"@graph":[{}]}}"#, vec!["{}"; n].join(",")).into_bytes()
}

/// The minimal loop with `n` further nodes `{"@id":"urn:n<i>"}` that nothing references: it loads.
fn orphans(n: usize) -> Vec<u8> {
    let nodes: String = (0..n)
        .map(|i| format!(r#",{{"@id":"urn:n{i}"}}"#))
        .collect();
    let end = MODEL.rfind(']').expect("the graph ends");
    format!("{}{nodes}{}", &MODEL[..end], &MODEL[end..]).into_bytes()
}

/// A chain of `n` `CDL.Reals.AddParameter` leaves, four nodes each (the leaf, its parameter, its
/// input and its output), driven by the root's boundary input and driving its boundary output,
/// three nodes more. With `attributes`, every input and output writes a `unit`, a `quantity`, a
/// `min` and a `max`, four of the members a node holds boxed.
fn chain(n: usize, attributes: bool) -> Vec<u8> {
    let attrs = if attributes {
        r#","S231:unit":"K","S231:quantity":"ThermodynamicTemperature","S231:min":0.0,"S231:max":400.0"#
    } else {
        ""
    };
    let leaves: Vec<String> = (0..n).map(|i| format!(r#"{{"@id":"urn:b{i}"}}"#)).collect();
    let mut nodes = vec![
        format!(
            r#"{{"@id":"urn:M","@type":"S231:Block","S231:containsBlock":[{}],"S231:hasInput":{{"@id":"urn:M.u"}},"S231:hasOutput":{{"@id":"urn:M.y"}}}}"#,
            leaves.join(",")
        ),
        format!(
            r#"{{"@id":"urn:M.u","@type":"S231:RealInput","S231:isOfDataType":{{"@id":"S231:Real"}},"S231:isConnectedTo":{{"@id":"urn:b0.u"}}{attrs}}}"#
        ),
        format!(
            r#"{{"@id":"urn:M.y","@type":"S231:RealOutput","S231:isOfDataType":{{"@id":"S231:Real"}}{attrs}}}"#
        ),
    ];
    for i in 0..n {
        let next = if i + 1 == n {
            "urn:M.y".to_owned()
        } else {
            format!("urn:b{}.u", i + 1)
        };
        nodes.push(format!(
            r#"{{"@id":"urn:b{i}","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.AddParameter","S231:hasParameter":{{"@id":"urn:b{i}.p"}},"S231:hasInput":{{"@id":"urn:b{i}.u"}},"S231:hasOutput":{{"@id":"urn:b{i}.y"}}}}"#
        ));
        nodes.push(format!(r#"{{"@id":"urn:b{i}.p","S231:value":1.5}}"#));
        nodes.push(format!(
            r#"{{"@id":"urn:b{i}.u","@type":"S231:RealInput","S231:isOfDataType":{{"@id":"S231:Real"}}{attrs}}}"#
        ));
        nodes.push(format!(
            r#"{{"@id":"urn:b{i}.y","@type":"S231:RealOutput","S231:isOfDataType":{{"@id":"S231:Real"}},"S231:isConnectedTo":{{"@id":"{next}"}}{attrs}}}"#
        ));
    }
    format!(r#"{{{CONTEXT},"@graph":[{}]}}"#, nodes.join(",")).into_bytes()
}

/// The reader's cost of `document`, and whether it read it.
fn read(document: &[u8]) -> (AllocationInfo, Result<(), CxfError>) {
    let mut result = None;
    let info = measure(|| {
        result = Some(import_cxf(document, &ResolveOptions::default()).map(|_| ()));
    });
    (info, result.expect("ran"))
}

/// The facade's cost of loading `document`, and whether it loaded.
fn load(document: &[u8]) -> (AllocationInfo, Result<(), OcError>) {
    let mut engine = Engine::new();
    let mut result = None;
    let info = measure(|| result = Some(engine.load_cxf(document).map(|_| ())));
    (info, result.expect("ran"))
}

/// Warm the reader's and the facade's one-time allocations up.
fn warm_up() {
    let _ = import_cxf(MODEL.as_bytes(), &ResolveOptions::default()).expect("reads");
    let _ = Engine::new().load_cxf(MODEL.as_bytes()).expect("loads");
}

/// The reader's peak a node over `n`, 2n and 4n units of `build` (`nodes(n)` nodes each), and
/// the peak over the nodes at each size; whether each reads is `reads`, and the facade's load
/// peaks no more than [`LOAD_ABOVE_READ_CEILING`] above the reader's.
fn per_node(
    build: impl Fn(usize) -> Vec<u8>,
    nodes: impl Fn(usize) -> usize,
    n: usize,
    reads: bool,
) -> (u64, Vec<u64>) {
    let mut peaks = Vec::new();
    let mut counts = Vec::new();
    for scale in [1, 2, 4] {
        let document = build(n * scale);
        let (reader, outcome) = read(&document);
        assert_eq!(outcome.is_ok(), reads, "{}: {outcome:?}", n * scale);
        let (facade, loaded) = load(&document);
        assert_eq!(loaded.is_ok(), reads, "{}: {loaded:?}", n * scale);
        assert!(
            facade.bytes_max <= reader.bytes_max + LOAD_ABOVE_READ_CEILING,
            "{}: the load peaked at {}, the reader at {}",
            n * scale,
            facade.bytes_max,
            reader.bytes_max
        );
        println!(
            "measured: the load {} above the read, of {LOAD_ABOVE_READ_CEILING}",
            facade.bytes_max.saturating_sub(reader.bytes_max)
        );
        peaks.push(reader.bytes_max);
        counts.push(nodes(n * scale) as u64);
    }
    let slope = (peaks[2] - peaks[0]) / (counts[2] - counts[0]);
    let each = peaks.iter().zip(&counts).map(|(p, c)| p / c).collect();
    (slope, each)
}

/// Assert `slope` and every peak a node in `each` are at most `ceiling` bytes.
fn assert_per_node(shape: &str, (slope, each): (u64, Vec<u64>), ceiling: u64) {
    println!(
        "measured: {shape}: {slope} bytes a node from 1x to 4x, {each:?} at each, of {ceiling}"
    );
    assert!(
        slope <= ceiling && each.iter().all(|peak| *peak <= ceiling),
        "{shape}: {slope} bytes a node from 1x to 4x, {each:?} at each, past {ceiling}"
    );
}

#[test]
#[cfg(target_pointer_width = "64")]
fn a_node_is_held_in_496_bytes() {
    // The seven value and term members are boxed, 32 or 56 bytes each inline; the keys no field
    // models are a pointer on the node and on each reference, so an edge is 32 bytes; and
    // `access`, `size_dims`, `fmu_path` and `cond_expr` are boxed strings of 16 bytes.
    // [measured: 496; 672 before issue #875, 528 with the pointer alone; base: 1,120]
    assert_eq!(std::mem::size_of::<oce_cxf::Node>() as u64, NODE_BYTES);
}

// What a node costs the read is a fixed size whatever it writes: one test for each shape of node
// (issue #1461), all at the ceiling a node of 672 bytes, as before issue #875, fails.
//
// The first three take the issue's 10,000, 20,000 and 40,000 nodes. A node costs the parse's node
// array: room for 98,304 nodes at once while the array grows to 65,536 for 40,000 nodes, about
// 2.46 nodes' room a node (1,219 bytes); then a node's own strings and the read's tables, which
// come after the array has stopped growing.
//
// The two chains take 5,000, 10,000 and 20,000: a loaded block costs far more time than a node
// that nothing references, and since the array grows by doubling, half the nodes have the same
// room each. `a_document_of_the_budget_loads_and_one_node_more_is_refused_before_any_is_built`
// and the first three hold the read at the larger sizes.

#[test]
fn a_node_with_a_relative_id_costs_the_read_a_fixed_size() {
    // The issue's shape, refused at expansion. [measured: 1,222 to 1,223 bytes a node; 1,656
    // before issue #875; base: 3,184]
    warm_up();
    assert_per_node(
        "relative @ids",
        per_node(relative_ids, |n| n, 10_000, false),
        BARE_NODE_CEILING,
    );
}

#[test]
fn an_empty_node_costs_the_read_a_fixed_size() {
    // `{}`, refused for its missing `@id`. [measured: 1,218, 406 times the document; 1,651
    // before issue #875; base: 3,287, 1,095 times]
    warm_up();
    assert_per_node(
        "{}",
        per_node(empty_nodes, |n| n, 10_000, false),
        BARE_NODE_CEILING,
    );
}

#[test]
fn a_node_that_is_only_an_id_costs_the_read_a_fixed_size() {
    // Beside the minimal loop: they load. [measured: 1,223 to 1,227; 1,655 to 1,659 before issue
    // #875; base: 4,252]
    warm_up();
    assert_per_node(
        "@id only",
        per_node(orphans, |n| n + MODEL_NODES, 10_000, true),
        BARE_NODE_CEILING,
    );
}

#[test]
fn a_node_of_a_wired_block_costs_the_read_a_fixed_size() {
    // `AddParameter` blocks, four nodes each, wired in a chain: they load. [measured: 1,481 to
    // 1,486; 1,762 to 1,765 before issue #875; base: 4,897]
    warm_up();
    assert_per_node(
        "AddParameter chain",
        per_node(|n| chain(n, false), |n| 4 * n + 3, 1_250, true),
        BLOCK_NODE_CEILING,
    );
}

#[test]
fn a_node_of_a_block_with_port_attributes_costs_the_read_a_fixed_size() {
    // The chain with a `unit`, a `quantity`, a `min` and a `max` on every port, four boxes on the
    // heap for each port node. [measured: 1,649 to 1,653; 1,951 to 1,953 before issue #875]
    warm_up();
    assert_per_node(
        "AddParameter chain with attributes",
        per_node(|n| chain(n, true), |n| 4 * n + 3, 1_250, true),
        ATTRIBUTED_BLOCK_NODE_CEILING,
    );
}

#[test]
fn a_read_peaks_where_its_parse_does() {
    // The read holds the parsed nodes and no copy of them: after the parse, what expansion,
    // lowering and the rest of the read hold for about 40,000 nodes stays under the parse's own
    // peak. One copy more would hold room for 65,536 nodes and 40,000 more at once, 52.3 MB, over
    // it. [measured: 49,078,541 for the read and for the parse alone, and 48,944,378 for both on
    // the issue's shape; 66,381,360 and 66,246,456 before issue #875; base: the read 170,119,073
    // and 127,332,535]
    warm_up();
    for document in [orphans(40_000), relative_ids(40_000)] {
        let mut parsed = None;
        let parse = measure(|| parsed = Some(parse_document(&document).expect("parses")));
        drop(parsed);
        let (reader, _) = read(&document);
        assert!(
            reader.bytes_max <= parse.bytes_max + 16 * 1_024,
            "the read peaked at {}, its parse at {}",
            reader.bytes_max,
            parse.bytes_max
        );
    }
}

/// The single budget refusal `result` carries.
fn assert_budget_refusal(result: Result<(), CxfError>) {
    let Err(CxfError::Validation { diagnostics, .. }) = result else {
        panic!("past the node budget: {result:?}");
    };
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, DiagCode::ResourceLimitExceeded);
    assert_eq!(diagnostics[0].subject, None);
}

#[test]
fn a_document_of_the_budget_loads_and_one_node_more_is_refused_before_any_is_built() {
    warm_up();
    // Exactly 65,536 nodes, the minimal loop and 65,513 nodes beside it, read and load, at the
    // node array's peak while it grows. [measured: 49,078,541 for the read and the load;
    // 66,381,360 before issue #875]
    let at = orphans(MAX_DOCUMENT_NODES - MODEL_NODES);
    let (reader, outcome) = read(&at);
    outcome.expect("a document of the budget reads");
    let (facade, loaded) = load(&at);
    loaded.expect("a document of the budget loads");
    println!(
        "measured: the budget: {} for the read, {} for the load, of {BUDGET_READ_CEILING}",
        reader.bytes_max, facade.bytes_max
    );
    assert!(
        reader.bytes_max <= BUDGET_READ_CEILING,
        "the reader peaked at {}",
        reader.bytes_max
    );
    assert!(facade.bytes_max <= reader.bytes_max + LOAD_ABOVE_READ_CEILING);
    // One node more is refused before the document is parsed: the count builds no node, and the
    // refusal costs its one diagnostic. [measured: 424 for the read and the load]
    let past = orphans(MAX_DOCUMENT_NODES - MODEL_NODES + 1);
    let (reader, outcome) = read(&past);
    assert_budget_refusal(outcome);
    println!(
        "measured: a refused document: {} for the read, of {REFUSAL_CEILING}",
        reader.bytes_max
    );
    assert!(
        reader.bytes_max <= REFUSAL_CEILING,
        "the refusal peaked at {}",
        reader.bytes_max
    );
    let (facade, loaded) = load(&past);
    let Err(OcError::Cxf { source: error, .. }) = loaded else {
        panic!("the facade refuses it at import: {loaded:?}");
    };
    assert_budget_refusal(Err(error));
    println!(
        "measured: a refused document of {} bytes: {} for the load, of {REFUSAL_CEILING}",
        past.len(),
        facade.bytes_max
    );
    assert!(
        facade.bytes_max <= REFUSAL_CEILING,
        "the load peaked at {}",
        facade.bytes_max
    );
}

#[test]
fn the_budget_bounds_the_cheapest_nodes_at_the_admission() {
    // `{}` costs the most for its bytes. At the budget the read builds every node and then refuses
    // each for its missing `@id`. Its peak is the nodes it holds, 65,536 of 496 bytes, and the
    // 65,536 refusals, about 340 bytes each: since issue #875 that is more than the node array's
    // room while it grows (48,758,784), which was the peak before. [measured: 54,769,586;
    // 66,060,952 before issue #875, the array's room alone 66,060,288]
    warm_up();
    let (reader, outcome) = read(&empty_nodes(MAX_DOCUMENT_NODES));
    let Err(CxfError::Validation { diagnostics, .. }) = outcome else {
        panic!("nodes with no @id are refused");
    };
    assert_eq!(diagnostics[0].code, DiagCode::MissingConnectorId);
    // The 22 MiB is an allowance for the refusals as measured (22,263,730 bytes for them), which
    // moves with the length of the diagnostic's message: it is not a bound on anything. What
    // holds a node to its size exactly is `a_node_is_held_in_496_bytes`.
    println!(
        "measured: a budget of {{}} nodes: {} for the read, of {EMPTY_BUDGET_READ_CEILING}",
        reader.bytes_max
    );
    assert!(
        reader.bytes_max <= EMPTY_BUDGET_READ_CEILING,
        "the reader peaked at {}",
        reader.bytes_max
    );
    // An 8 MiB document of them, 2.8 million nodes, is refused before one is built. [measured:
    // 424; computed, (2^21 + 2^22) nodes' room at once: about 3.1 GB at 496 bytes a node without
    // the budget, about 7.8 GB on the base with its 1,120-byte node and its expansion's clone]
    let admission = empty_nodes(oce_api::MAX_CXF_BYTES / 3 - 40);
    assert!(admission.len() <= oce_api::MAX_CXF_BYTES);
    let (facade, loaded) = load(&admission);
    let Err(OcError::Cxf { source: error, .. }) = loaded else {
        panic!("the facade refuses it at import: {loaded:?}");
    };
    assert_budget_refusal(Err(error));
    println!(
        "measured: a refused document of {} bytes: {} for the load, of {REFUSAL_CEILING}",
        admission.len(),
        facade.bytes_max
    );
    assert!(
        facade.bytes_max <= REFUSAL_CEILING,
        "the load peaked at {}",
        facade.bytes_max
    );
}
