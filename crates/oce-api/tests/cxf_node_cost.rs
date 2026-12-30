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
//! ceilings have headroom over what was measured, which each test prints; in brackets is what the
//! same document cost before a named issue or on the base. A ceiling sits below what one copy of
//! the nodes more would cost.

#![allow(clippy::print_stdout)] // What a test measured is the example the published row gives.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, OcError};
use oce_cxf::{CxfError, MAX_DOCUMENT_NODES, ResolveOptions, import_cxf, parse_document};
use oce_diag::DiagCode;

use crate::cxf_minted_array_cost::MODEL;

const CONTEXT: &str = r#""@context":{"S231":"http://data.ashrae.org/S231#"}"#;

/// The `@graph` nodes of [`MODEL`], the minimal loop.
const MODEL_NODES: usize = 23;

// The figures the tests below hold, which `docs/host-responsibilities.md` publishes under "What
// the nodes of a document cost" (issue #1471). `scripts/docs/test_node_cost_figures.py`, in the
// `docs` job of every pull request, reads the constants and each call of `assert_at_most`, and
// holds the page to them: write each as a plain number, compare a measured figure through
// `assert_at_most` alone, and pass it the bare constant. `cargo nextest run -p oce-api --test
// facade_allocation_census --success-output final -E 'test(cxf_node_cost::)'` prints every
// measured figure, which the page gives as dated examples.

/// The most nodes a document may list.
const BUDGET_NODES: usize = 65_536;
const _: () = assert!(BUDGET_NODES == MAX_DOCUMENT_NODES);

/// Node counts well inside a doubling of the parse's node array.
const NODE_COUNTS: [usize; 3] = [10_000, 20_000, 40_000];

/// Node counts just past a doubling of it, where a node costs the most.
const NODE_COUNTS_PAST_DOUBLING: [usize; 2] = [16_385, 32_769];

/// As [`NODE_COUNTS`], for a chain of blocks of four nodes and three nodes more.
const CHAIN_COUNTS: [usize; 3] = [5_003, 10_003, 20_003];

/// As [`NODE_COUNTS_PAST_DOUBLING`], for the chain.
const CHAIN_COUNTS_PAST_DOUBLING: [usize; 2] = [8_195, 32_771];

/// What the parse holds one node in, whatever the node writes.
const NODE_BYTES: u64 = 496;

/// What the nodes of a document of the budget are held in.
const NODES_HELD: u64 = 32_505_856;
const _: () = assert!(NODES_HELD == BUDGET_NODES as u64 * NODE_BYTES);

/// The room the parse's node array holds at most while it grows to the budget: room for 32,768
/// nodes and for 65,536 at once.
const NODE_ARRAY_PEAK: u64 = 48_758_784;
const _: () = assert!(NODE_ARRAY_PEAK == NODES_HELD / 2 + NODES_HELD);

/// The read's peak a node for a node that nothing references: `{}`, or only an `@id`.
const BARE_NODE_CEILING: u64 = 1_260;

/// The same just past a doubling.
const BARE_NODE_PAST_DOUBLING_CEILING: u64 = 1_530;

/// The read's peak a node for `AddParameter` blocks of four nodes.
const BLOCK_NODE_CEILING: u64 = 1_520;

/// The same just past a doubling.
const BLOCK_NODE_PAST_DOUBLING_CEILING: u64 = 1_750;

/// The read's peak a node for the blocks with a `unit`, `quantity`, `min` and `max` on each port.
const ATTRIBUTED_BLOCK_NODE_CEILING: u64 = 1_660;

/// The same just past a doubling.
const ATTRIBUTED_BLOCK_NODE_PAST_DOUBLING_CEILING: u64 = 1_910;

/// What the load of each document above peaks at above its read, and of [`orphans`] at the budget.
const LOAD_ABOVE_READ_CEILING: u64 = 65_536;

/// What the read of nodes with only an `@id` peaks at above its parse.
const READ_ABOVE_PARSE_CEILING: u64 = 16_384;

/// The read's peak for a budget of nodes with only an `@id`: the node array and 1 MiB.
const BARE_BUDGET_READ_CEILING: u64 = 49_807_360;
const _: () = assert!(BARE_BUDGET_READ_CEILING == NODE_ARRAY_PEAK + 1_024 * 1_024);

/// The read's peak for a budget of `{}` nodes, each refused: the nodes and 22 MiB of refusals.
const EMPTY_BUDGET_READ_CEILING: u64 = 55_574_528;
const _: () = assert!(EMPTY_BUDGET_READ_CEILING == NODES_HELD + 22 * 1_024 * 1_024);

/// The read's peak for [`heaviest_read`].
const HEAVIEST_READ_CEILING: u64 = 118_500_000;

/// The read's peak for [`heaviest_load`].
const HEAVIEST_LOAD_READ_CEILING: u64 = 94_500_000;

/// The load's peak for [`heaviest_load`].
const HEAVIEST_LOAD_CEILING: u64 = 254_000_000;

/// What the load of [`heaviest_load`] peaks at above its read.
const HEAVIEST_LOAD_ABOVE_READ_CEILING: u64 = 160_000_000;

/// What the refusal of a document past the budget costs where no key holds an escape.
const REFUSAL_CEILING: u64 = 1_024;

/// What it costs for [`escaped_text`], a key or a text of nearly 8 MiB with an escape at each end.
const ESCAPED_REFUSAL_CEILING: u64 = 25_166_848;
const _: () =
    assert!(ESCAPED_REFUSAL_CEILING == 3 * oce_api::MAX_CXF_BYTES as u64 + REFUSAL_CEILING);

/// Print `measured`, and fail when it is past `ceiling`.
fn assert_at_most(what: &str, measured: u64, ceiling: u64) {
    println!("measured: {what}: {measured} of {ceiling}");
    assert!(measured <= ceiling, "{what}: {measured}, past {ceiling}");
}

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

/// The minimal loop with `nodes` beside it, which nothing in it references.
fn beside_the_loop(nodes: &[String]) -> Vec<u8> {
    let end = MODEL.rfind(']').expect("the graph ends");
    format!("{},{}{}", &MODEL[..end], nodes.join(","), &MODEL[end..]).into_bytes()
}

/// `n` nodes, the minimal loop's and further ones `{"@id":"urn:n<i>"}`: it loads.
fn orphans(n: usize) -> Vec<u8> {
    let nodes: Vec<String> = (0..n - MODEL_NODES)
        .map(|i| format!(r#"{{"@id":"urn:n{i}"}}"#))
        .collect();
    beside_the_loop(&nodes)
}

/// `count` nodes: a chain of `CDL.Reals.AddParameter` leaves, four nodes each (the leaf, its
/// parameter, its input and its output), driven by the root's boundary input and driving its
/// boundary output, three nodes more. With `attributes`, every input and output writes a `unit`,
/// a `quantity`, a `min` and a `max`, four of the members a node holds boxed.
fn chain(count: usize, attributes: bool) -> Vec<u8> {
    let n = (count - 3) / 4;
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
    assert_eq!(nodes.len(), count);
    format!(r#"{{{CONTEXT},"@graph":[{}]}}"#, nodes.join(",")).into_bytes()
}

/// The document of the node budget, within the 8 MiB admission, with the highest read peak found
/// that loads. Every node but the minimal loop's writes three empty terms, a `max` and a key no
/// field models (each a box of its own), and one holds a `min` of 1,048,476 zeros, which fills the
/// list budget but for 100 elements.
///
/// The search (issue #1471) tried 66 documents: chains and fan-outs of
/// blocks with short and long names, class paths written out and through a prefix, each attribute
/// alone and together, each term and value on bare nodes, with and without the list, a window of
/// the whole state budget, labels up to the label budget and a written matrix of 128 to 991 rows.
/// It is a search and no proof: a document that fills other budgets may cost more.
fn heaviest_read() -> Vec<u8> {
    let rest = r#","":0,"S231:unit":"","S231:quantity":"","S231:displayUnit":"","S231:max":0"#;
    let mut nodes: Vec<String> = (MODEL_NODES + 1..BUDGET_NODES)
        .map(|i| format!(r#"{{"@id":"n:{i}"{rest}}}"#))
        .collect();
    let zeros = vec!["0"; oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS - 100].join(",");
    nodes.push(format!(r#"{{"@id":"n:list","S231:min":[{zeros}]}}"#));
    beside_the_loop(&nodes)
}

/// The document of the node budget, within the 8 MiB admission, with the highest load peak found
/// (the search is [`heaviest_read`]'s). A `TriggeredMovingMean` whose window fills the run state
/// budget, a `MatrixGain` of 360 by 360 written out, near the canonical encoding's budget, and
/// 16,180 `AddParameter` blocks with a `min`, a `max` and a `displayUnit` on each port, whose
/// inputs and the gain's one output drives with a `unit` and a `quantity` of 240 bytes, near the
/// label budget.
fn heaviest_load() -> Vec<u8> {
    let (blocks, side, window) = (16_180, 360, 4_194_300);
    let port = |id: &str, kind: &str, side: &str, rest: &str| {
        format!(
            r#"{{"@id":"{id}","@type":"S231:{kind}{side}","S231:isOfDataType":{{"@id":"S231:{kind}"}}{rest}}}"#
        )
    };
    // One reference is written without its list, as an output's one connection is.
    let refs = |ids: Vec<String>| {
        let ids: Vec<String> = ids
            .iter()
            .map(|id| format!(r#"{{"@id":"{id}"}}"#))
            .collect();
        if let [id] = ids.as_slice() {
            return id.clone();
        }
        format!("[{}]", ids.join(","))
    };
    let leaf = |id: &str, class: &str, parameter: &str, inputs: Vec<String>, outputs| {
        format!(
            r#"{{"@id":"{id}","@type":"{class}","S231:hasParameter":{{"@id":"{id}.{parameter}"}},"S231:hasInput":{},"S231:hasOutput":{}}}"#,
            refs(inputs),
            refs(outputs)
        )
    };
    let gain_ports = |name: &str| (0..side).map(|i| format!("u:g.{name}_{}", i + 1)).collect();
    let names = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();

    let mut contained = names(&["u:g", "u:w"]);
    contained.extend((0..blocks).map(|i| format!("u:{i}")));
    let to = |targets: Vec<String>| format!(r#","S231:isConnectedTo":{}"#, refs(targets));
    let mut nodes = vec![
        format!(
            r#"{{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{},"S231:hasInput":{},"S231:hasOutput":{}}}"#,
            refs(contained),
            refs(names(&["u:M.u", "u:M.t"])),
            refs(names(&["u:M.y"]))
        ),
        port("u:M.u", "Real", "Input", &to(names(&["u:0.u", "u:w.u"]))),
        port("u:M.t", "Boolean", "Input", &to(names(&["u:w.trigger"]))),
        port("u:M.y", "Real", "Output", ""),
        leaf(
            "u:w",
            "d:TriggeredMovingMean",
            "n",
            names(&["u:w.u", "u:w.trigger"]),
            names(&["u:w.y"]),
        ),
        format!(r#"{{"@id":"u:w.n","S231:value":{window}}}"#),
        port("u:w.u", "Real", "Input", ""),
        port("u:w.trigger", "Boolean", "Input", ""),
        port("u:w.y", "Real", "Output", ""),
        leaf("u:g", "c:MatrixGain", "K", gain_ports("u"), gain_ports("y")),
        format!(
            r#"{{"@id":"u:g.K","@type":"S231:Parameter","S231:isArray":true,"S231:numberDimensions":2,"S231:sizeOfDimensions":"({side}, {side})","S231:value":[{}]}}"#,
            vec!["0"; side * side].join(",")
        ),
    ];
    for (name, kind) in [("u", "Input"), ("y", "Output")] {
        let ports: Vec<String> = gain_ports(name);
        nodes.extend(ports.iter().map(|id| port(id, "Real", kind, "")));
    }
    let attributes = r#","S231:min":0,"S231:max":9,"S231:displayUnit":"K""#;
    for i in 0..blocks {
        let id = format!("u:{i}");
        let output = match i {
            0 => {
                let mut driven: Vec<String> = (1..blocks).map(|i| format!("u:{i}.u")).collect();
                driven.extend::<Vec<String>>(gain_ports("u"));
                let (unit, quantity) = ("K".repeat(240), "Q".repeat(240));
                let labels = format!(r#","S231:unit":"{unit}","S231:quantity":"{quantity}""#);
                format!("{attributes}{labels}{}", to(driven))
            }
            1 => format!("{attributes}{}", to(names(&["u:M.y"]))),
            _ => attributes.to_owned(),
        };
        nodes.push(leaf(
            &id,
            "c:AddParameter",
            "p",
            vec![format!("{id}.u")],
            vec![format!("{id}.y")],
        ));
        nodes.push(format!(r#"{{"@id":"{id}.p","S231:value":1.5}}"#));
        nodes.push(port(&format!("{id}.u"), "Real", "Input", attributes));
        nodes.push(port(&format!("{id}.y"), "Real", "Output", &output));
    }
    let cdl = "http://example.org#Buildings.Controls.OBC.CDL";
    let context = format!(
        r#""@context":{{"S231":"http://data.ashrae.org/S231#","c":"{cdl}.Reals.","d":"{cdl}.Discrete."}}"#
    );
    let blocks_and_ports = nodes.len();
    nodes.extend((blocks_and_ports..BUDGET_NODES).map(|i| format!(r#"{{"@id":"n:{i}"}}"#)));
    assert_eq!(nodes.len(), BUDGET_NODES);
    format!(r#"{{{context},"@graph":[{}]}}"#, nodes.join(",")).into_bytes()
}

/// One node past the budget, in as many bytes as the facade admits: `{}` nodes after one that
/// writes `before`, a text that fills the rest with an escape at each end, and `after`.
fn escaped_text(before: &str, after: &str) -> Vec<u8> {
    let around = |text: &str| {
        let first = format!(r#"{before}\u0041{text}\u0041{after}"#);
        let rest = vec!["{}"; BUDGET_NODES].join(",");
        format!(r#"{{{CONTEXT},"@graph":[{first},{rest}]}}"#).into_bytes()
    };
    let document = around(&"a".repeat(oce_api::MAX_CXF_BYTES - around("").len()));
    assert_eq!(document.len(), oce_api::MAX_CXF_BYTES);
    document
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

/// The read's peak for `document`, which it reads.
fn read_peak(document: &[u8]) -> u64 {
    let (reader, outcome) = read(document);
    outcome.expect("the document reads");
    reader.bytes_max
}

/// The load's peak for `document`, which it loads.
fn load_peak(document: &[u8]) -> u64 {
    let (facade, outcome) = load(document);
    outcome.expect("the document loads");
    facade.bytes_max
}

/// The reader's highest peak a node, rounded up, over documents of `counts` nodes that `build`
/// makes, and from the first of them to the last, a node more; whether each reads is `reads`, and
/// the facade's load of each peaks where the read does.
fn node_peak(build: impl Fn(usize) -> Vec<u8>, counts: &[usize], reads: bool) -> u64 {
    let mut peaks = Vec::new();
    for &count in counts {
        let document = build(count);
        let (reader, outcome) = read(&document);
        assert_eq!(outcome.is_ok(), reads, "{count}: {outcome:?}");
        let (facade, loaded) = load(&document);
        assert_eq!(loaded.is_ok(), reads, "{count}: {loaded:?}");
        assert_at_most(
            "the load above the read",
            facade.bytes_max.saturating_sub(reader.bytes_max),
            LOAD_ABOVE_READ_CEILING,
        );
        peaks.push((count as u64, reader.bytes_max));
    }
    let (first, last) = (peaks[0], peaks[peaks.len() - 1]);
    let slope = (last.1 - first.1) / (last.0 - first.0);
    let each = peaks.iter().map(|(count, peak)| peak.div_ceil(*count));
    each.fold(slope, u64::max)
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

// What a node costs the read, whatever it writes: one test for each shape of node (issue #1461).
// Every ceiling is one that a node of 672 bytes, as before issue #875, fails.
//
// A node costs the parse's node array, then its own strings and the read's tables, which come
// after the array has stopped growing. The array holds its old room and twice that while it
// grows, so its room for each node depends on where the count stands between two doublings. For
// 10,000, 20,000 and 40,000 nodes that is about 2.46 nodes' room (1,219 bytes). One node past a
// doubling it is nearly 3 (1,488 bytes), which no count exceeds; that bounds the array and not the
// read, whose strings, tables and fixed costs come on top. So each shape is held at counts of both
// kinds, and only at those counts.

#[test]
fn a_node_with_a_relative_id_costs_the_read_a_fixed_size() {
    // The issue's shape, refused at expansion. [1,656 before issue #875; base: 3,184]
    warm_up();
    assert_at_most(
        "a relative @id",
        node_peak(relative_ids, &NODE_COUNTS, false),
        BARE_NODE_CEILING,
    );
    assert_at_most(
        "a relative @id, past a doubling",
        node_peak(relative_ids, &NODE_COUNTS_PAST_DOUBLING, false),
        BARE_NODE_PAST_DOUBLING_CEILING,
    );
}

#[test]
fn an_empty_node_costs_the_read_a_fixed_size() {
    // `{}`, refused for its missing `@id`. [1,651 before issue #875; base: 3,287, 1,095 times
    // the document]
    warm_up();
    assert_at_most(
        "{}",
        node_peak(empty_nodes, &NODE_COUNTS, false),
        BARE_NODE_CEILING,
    );
    assert_at_most(
        "{}, past a doubling",
        node_peak(empty_nodes, &NODE_COUNTS_PAST_DOUBLING, false),
        BARE_NODE_PAST_DOUBLING_CEILING,
    );
}

#[test]
fn a_node_that_is_only_an_id_costs_the_read_a_fixed_size() {
    // Beside the minimal loop: they load. [1,655 to 1,659 before issue #875; base: 4,252]
    warm_up();
    assert_at_most(
        "only an @id",
        node_peak(orphans, &NODE_COUNTS, true),
        BARE_NODE_CEILING,
    );
    assert_at_most(
        "only an @id, past a doubling",
        node_peak(orphans, &NODE_COUNTS_PAST_DOUBLING, true),
        BARE_NODE_PAST_DOUBLING_CEILING,
    );
}

#[test]
fn a_node_of_a_wired_block_costs_the_read_a_fixed_size() {
    // `AddParameter` blocks, four nodes each, wired in a chain: they load. [1,762 to 1,765 before
    // issue #875; base: 4,897]
    warm_up();
    assert_at_most(
        "blocks",
        node_peak(|n| chain(n, false), &CHAIN_COUNTS, true),
        BLOCK_NODE_CEILING,
    );
}

#[test]
fn a_node_of_a_wired_block_past_a_doubling_costs_the_read_a_fixed_size() {
    warm_up();
    assert_at_most(
        "blocks, past a doubling",
        node_peak(|n| chain(n, false), &CHAIN_COUNTS_PAST_DOUBLING, true),
        BLOCK_NODE_PAST_DOUBLING_CEILING,
    );
}

#[test]
fn a_node_of_a_block_with_port_attributes_costs_the_read_a_fixed_size() {
    // The chain with a `unit`, a `quantity`, a `min` and a `max` on every port, four boxes on the
    // heap for each port node. [1,951 to 1,953 before issue #875]
    warm_up();
    assert_at_most(
        "blocks with port attributes",
        node_peak(|n| chain(n, true), &CHAIN_COUNTS, true),
        ATTRIBUTED_BLOCK_NODE_CEILING,
    );
}

#[test]
fn a_node_of_a_block_with_port_attributes_past_a_doubling_costs_the_read_a_fixed_size() {
    warm_up();
    assert_at_most(
        "blocks with port attributes, past a doubling",
        node_peak(|n| chain(n, true), &CHAIN_COUNTS_PAST_DOUBLING, true),
        ATTRIBUTED_BLOCK_NODE_PAST_DOUBLING_CEILING,
    );
}

/// What the read of `document` peaks at above its parse alone.
fn read_above_parse(document: &[u8]) -> u64 {
    let mut parsed = None;
    let parse = measure(|| parsed = Some(parse_document(document).expect("parses")));
    drop(parsed);
    read(document).0.bytes_max.saturating_sub(parse.bytes_max)
}

#[test]
fn a_read_peaks_where_its_parse_does() {
    // The read holds the parsed nodes and no copy of them: after the parse, what expansion,
    // lowering and the rest of the read hold for 40,000 nodes stays under the parse's own peak.
    // One copy more would hold room for 65,536 nodes and 40,000 more at once, 52.3 MB, over it.
    // [base: the read 170,119,073 and 127,332,535]
    warm_up();
    assert_at_most(
        "only an @id, the read above the parse",
        read_above_parse(&orphans(NODE_COUNTS[2])),
        READ_ABOVE_PARSE_CEILING,
    );
    assert_at_most(
        "a relative @id, the read above the parse",
        read_above_parse(&relative_ids(NODE_COUNTS[2])),
        READ_ABOVE_PARSE_CEILING,
    );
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

/// What the read and the facade's load, whichever is more, peak at for `document`, which each
/// refuses for its nodes before one is built.
fn refusal_peak(document: &[u8]) -> u64 {
    let (reader, outcome) = read(document);
    assert_budget_refusal(outcome);
    let (facade, loaded) = load(document);
    let Err(OcError::Cxf { source: error, .. }) = loaded else {
        panic!("the facade refuses it at import: {loaded:?}");
    };
    assert_budget_refusal(Err(error));
    reader.bytes_max.max(facade.bytes_max)
}

#[test]
fn a_document_of_the_budget_loads_and_one_node_more_is_refused_before_any_is_built() {
    warm_up();
    // Exactly 65,536 nodes, the minimal loop and 65,513 nodes beside it, read and load, at the
    // node array's peak while it grows. It is a light document of the budget: the
    // heaviest found are below. [66,381,360 before issue #875]
    let at = orphans(BUDGET_NODES);
    let (reader, facade) = (read_peak(&at), load_peak(&at));
    assert_at_most(
        "a budget of nodes with only an @id, read",
        reader,
        BARE_BUDGET_READ_CEILING,
    );
    assert_at_most(
        "a budget of nodes with only an @id, the load above the read",
        facade.saturating_sub(reader),
        LOAD_ABOVE_READ_CEILING,
    );
    // One node more is refused before the document is parsed: the count builds no node, and the
    // refusal costs its one diagnostic.
    assert_at_most(
        "a node past the budget, refused",
        refusal_peak(&orphans(BUDGET_NODES + 1)),
        REFUSAL_CEILING,
    );
}

#[test]
fn the_heaviest_read_found_at_the_budget_stays_under_its_ceiling() {
    warm_up();
    let document = heaviest_read();
    let (reader, facade) = (read_peak(&document), load_peak(&document));
    assert_at_most("the heaviest read", reader, HEAVIEST_READ_CEILING);
    assert_at_most(
        "the heaviest read, the load above it",
        facade.saturating_sub(reader),
        LOAD_ABOVE_READ_CEILING,
    );
}

#[test]
fn the_heaviest_load_found_at_the_budget_stays_under_its_ceilings() {
    // The model outweighs the document it came from: the run state twice (the live arena
    // and the checked frame's), the labels, the matrix and the blocks.
    warm_up();
    let document = heaviest_load();
    let (reader, facade) = (read_peak(&document), load_peak(&document));
    assert_at_most(
        "the heaviest load, read",
        reader,
        HEAVIEST_LOAD_READ_CEILING,
    );
    assert_at_most("the heaviest load", facade, HEAVIEST_LOAD_CEILING);
    assert_at_most(
        "the heaviest load, above its read",
        facade.saturating_sub(reader),
        HEAVIEST_LOAD_ABOVE_READ_CEILING,
    );
}

#[test]
fn a_refusal_costs_up_to_three_times_an_escaped_text() {
    // The count reads a key, and a text in a value held as plain JSON, as the parse does, and
    // `serde_json` decodes one with an escape into a buffer. The buffer grows when a text of `n`
    // bytes so far does not fit its room `r`, to the larger of `2r` and `n`, holding the old room
    // and the new at once: as `r < n`, less than `3n`. It is kept for the next text, so nothing
    // else adds up, and `n` is at most the document's length. So no document the facade admits
    // costs a budget's refusal more than three times 8 MiB and the diagnostic, the ceiling here;
    // a text with an escape at each end comes near it, its last character doubling a full buffer.
    warm_up();
    assert_at_most(
        "an escaped key, refused",
        refusal_peak(&escaped_text(r#"{""#, r#"":0}"#)),
        ESCAPED_REFUSAL_CEILING,
    );
    assert_at_most(
        "an escaped text under a key no field models, refused",
        refusal_peak(&escaped_text(r#"{"k":""#, r#""}"#)),
        ESCAPED_REFUSAL_CEILING,
    );
}

#[test]
fn the_budget_bounds_the_cheapest_nodes_at_the_admission() {
    // `{}` costs the most for its bytes. At the budget the read builds every node and then refuses
    // each for its missing `@id`. Its peak is the nodes it holds, 65,536 of 496 bytes, and the
    // 65,536 refusals, about 340 bytes each: since issue #875 that is more than the node array's
    // room while it grows (48,758,784), which was the peak before. [66,060,952 before issue #875,
    // the array's room alone 66,060,288]
    //
    // The ceiling's 22 MiB for the refusals is room over what they measured (22,263,730 bytes),
    // which moves with the length of the diagnostic's message: a longer message may raise it.
    // What holds a node to its size exactly is `a_node_is_held_in_496_bytes`.
    warm_up();
    let (reader, outcome) = read(&empty_nodes(BUDGET_NODES));
    let Err(CxfError::Validation { diagnostics, .. }) = outcome else {
        panic!("nodes with no @id are refused");
    };
    assert_eq!(diagnostics[0].code, DiagCode::MissingConnectorId);
    assert_at_most(
        "a budget of {} nodes, refused",
        reader.bytes_max,
        EMPTY_BUDGET_READ_CEILING,
    );
    // An 8 MiB document of them, 2.8 million nodes, is refused before one is built. [computed,
    // (2^21 + 2^22) nodes' room at once: about 3.1 GB at 496 bytes a node without the budget,
    // about 7.8 GB on the base with its 1,120-byte node and its expansion's clone]
    assert_at_most(
        "8 MiB of {} nodes, refused",
        refusal_peak(&empty_nodes(oce_api::MAX_CXF_BYTES / 3 - 40)),
        REFUSAL_CEILING,
    );
}
