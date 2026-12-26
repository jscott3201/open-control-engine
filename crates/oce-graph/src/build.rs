//! BUILD step 1 — the direct-feedthrough DAG (`01-execution-model.md` §4).
//!
//! The dependency graph is **not** the connection graph; it is the *direct-feedthrough* graph over
//! connector vertices (CDL §7.16). It has two edge sources (`01` §4.1): connection edges (producer
//! output → consumer input) and block-internal input → output edges emitted **only** where the
//! block's output algebraically depends on that input. A loop-breaker `[S]` block (`Pre`,
//! `UnitDelay`, an integrator) reports no feedthrough on its state-bearing path, emits no internal
//! edge, and thereby *cuts* the graph so the otherwise-cyclic feedback is legal (`01` §4.2/§4.3).
//!
//! # Whom BUILD asks
//!
//! An `[S]` block is asked [`Block::feeds_through`] for each `(input, output)` pair, as the blob
//! decoder asks it, and never for its description: which of its inputs it reads when it fires
//! follows from these edges alone, so an input a description left out would hide a loop. An `[A]`
//! block is read from its description ([`Block::feedthrough_inputs`]), and a wrong one cannot let
//! a loop load: the block-level sort makes an `[A]` block wait for every input whatever it says
//! (`topo.rs`).
//!
//! # Two forms of one graph
//!
//! [`build_feedthrough_dag`] lists every edge. [`compile`](crate::compile) sorts a second form of
//! the same graph, in which the edges of a **dense** block, one whose outputs read every input
//! ([`FeedthroughInputs::All`]), pass through one extra vertex, its **hub**: `n` inputs and `m`
//! outputs are `n + m` edges there and `n × m` in the list. A model is hostile input, and a
//! `CDL.Reals.Sort` of `n` inputs is a few bytes of parameters beside its ports and has `2n²`
//! edges. The two forms give the same schedule and the same refusal; `topo.rs` says why.
//!
//! # Cost
//!
//! The form `compile` sorts takes `O(connectors + connections + Σ listed inputs + Σ scanned
//! pairs)` time and memory. The listed inputs are those the outputs' descriptions name one by
//! one; the scanned pairs are, for each output of an `[S]` block and each output answering
//! [`FeedthroughInputs::Scan`], its block's input count. Every registry class whose port count a
//! parameter sets describes its inputs and lists at most one for each of its ports, and none of
//! them has both a state and an input; every other class has a fixed port count (`oce-blocks`'
//! `tests/feedthrough_inputs.rs` holds this). So for a model of registry blocks, which is every
//! model a document can name, the whole is linear in connectors plus blocks. The listed form costs
//! one entry for every edge.

use alloc::{boxed::Box, vec, vec::Vec};
use oce_blocks::{Block, BlockKind, FeedthroughInputs};
use oce_model::{ConnectorId, Model};

use crate::work;

/// Build the alias/gather map (`01` §9 note (i)): `driver_of[input] = output` for every connection
/// target (single assignment guarantees one driver per input), and `driver_of[c] = c` for every
/// undriven connector (outputs and host-staged external inputs read their own slot). The tick's
/// `gather_inputs` then reads `values[driver_of[input]]` — no per-tick connection copies.
#[must_use]
pub fn build_driver_of(model: &Model) -> Vec<ConnectorId> {
    let mut driver_of: Vec<ConnectorId> = (0..model.connectors.len() as u32)
        .map(ConnectorId)
        .collect();
    for c in &model.connections {
        driver_of[c.to.0 as usize] = c.from;
    }
    driver_of
}

/// The direct-feedthrough dependency graph over connector vertices (`01` §4.4), held as adjacency
/// lists in dense `ConnectorId` space (0-based). An edge `u → v` means **`u` must be finalized
/// before `v`**, so `v` depends on `u`.
///
/// Every edge is an entry of its own, so the graph of a dense block grows with its inputs times its
/// outputs ([`build_feedthrough_dag`]).
///
/// ```compile_fail,E0639
/// use oce_graph::FeedthroughDag;
/// fn rebuild(row: FeedthroughDag) { let _ = FeedthroughDag { ..row }; }
/// ```
///
/// ```
/// use oce_graph::FeedthroughDag;
/// fn inspect(row: FeedthroughDag) { let FeedthroughDag { .. } = row; }
/// ```
#[non_exhaustive]
pub struct FeedthroughDag {
    /// Number of connector vertices (equals `model.connectors.len()`).
    pub n: usize,
    /// `succ[v]` = the out-neighbours of `v` (the vertices that directly depend on `v`).
    pub succ: Vec<Vec<ConnectorId>>,
    /// In-degree of each vertex; consumed (and decremented) by the Kahn sort (`01` §6).
    pub indeg: Vec<u32>,
}

impl FeedthroughDag {
    /// An empty graph sized for `n` connector vertices.
    #[must_use]
    pub fn with_capacity(n: usize) -> Self {
        Self {
            n,
            succ: vec![Vec::new(); n],
            indeg: vec![0; n],
        }
    }

    /// Add a dependency edge `from → to` (so `to` depends on `from`); bumps `to`'s in-degree.
    pub fn add_edge(&mut self, from: ConnectorId, to: ConnectorId) {
        work::steps(1);
        self.succ[from.0 as usize].push(to);
        self.indeg[to.0 as usize] += 1;
    }

    // The graph `build_hub_dag` draws holds hubs too: the vertices from `n` up, whose entries in
    // `succ` and `indeg` follow the connectors'. An edge into one is an input of its block and an
    // edge out of one an output that reads every input. Only `compile` makes such a graph, and it
    // hands it to nothing but the sort, so a graph a caller holds never has one.

    /// Whether `v` is a hub and not a connector.
    pub(crate) fn is_hub(&self, v: ConnectorId) -> bool {
        v.0 as usize >= self.n
    }

    /// Add a hub that every connector of `inputs` leads to.
    fn add_hub(&mut self, inputs: &[ConnectorId]) -> ConnectorId {
        // Connectors and one hub per block: no model reaches 2³² of them, whose connector arena
        // alone would be over 500 GiB.
        let hub = ConnectorId(self.succ.len() as u32);
        self.succ.push(Vec::new());
        self.indeg.push(0);
        for &input in inputs {
            self.add_edge(input, hub);
        }
        hub
    }
}

/// BUILD step 1: construct the direct-feedthrough DAG from the flattened [`Model`] and the
/// instantiated, parameter-resolved block impls (`blocks[i]` is the impl for `BlockId(i)`; index
/// equals `BlockId.0`).
///
/// Both edge passes iterate in **deterministic order** — connections in their stored order, blocks
/// in `BlockId` order, ports in declared connector order — so the adjacency lists are themselves
/// order-stable. The schedule does not depend on that order ([`topo_sort`](crate::topo_sort)). It
/// assumes the model is flattened and validated (dense, in-range ids); structural validation of the
/// model is an ingest/validate concern (`04` / `oce-validate`), not BUILD.
///
/// The result holds one entry for every edge, and a block whose `m` outputs each read all of its
/// `n` inputs has `n × m` of them: time and memory grow with that product, whatever the length of
/// the document that names the block. [`compile`](crate::compile) does not call this and does not
/// pay it. A tool that does should bound the models it takes.
#[must_use]
pub fn build_feedthrough_dag(model: &Model, blocks: &[Box<dyn Block>]) -> FeedthroughDag {
    draw(model, blocks, false)
}

/// The graph of [`build_feedthrough_dag`] with the edges of each dense block drawn through one hub
/// (the module text): what [`compile`](crate::compile) sorts, in room that grows with the model.
pub(crate) fn build_hub_dag(model: &Model, blocks: &[Box<dyn Block>]) -> FeedthroughDag {
    draw(model, blocks, true)
}

/// Draw the graph, listing the edges of a dense block or, with `hubs`, passing them through one.
fn draw(model: &Model, blocks: &[Box<dyn Block>], hubs: bool) -> FeedthroughDag {
    debug_assert_eq!(
        blocks.len(),
        model.blocks.len(),
        "blocks must be 1:1 with model.blocks, indexed by BlockId.0"
    );
    let mut dag = FeedthroughDag::with_capacity(model.connectors.len());

    // (a) Connection edges: producer output → consumer input. The consumer depends on the producer.
    for c in &model.connections {
        dag.add_edge(c.from, c.to);
    }

    // (b) Block-internal input → output edges, only where the output feeds through from the input.
    for blk in &model.blocks {
        let blk_impl = blocks[blk.id.0 as usize].as_ref();
        let described = blk_impl.kind() == BlockKind::Algebraic;
        let mut block_hub = None;
        for (j, &y) in blk.outputs.iter().enumerate() {
            let inputs = if described {
                work::queries(1);
                blk_impl.feedthrough_inputs(j)
            } else {
                FeedthroughInputs::Scan
            };
            // A block without inputs gets no hub: nothing would ever open it.
            if hubs && inputs == FeedthroughInputs::All && !blk.inputs.is_empty() {
                let hub = *block_hub.get_or_insert_with(|| dag.add_hub(&blk.inputs));
                dag.add_edge(hub, y);
                continue;
            }
            if inputs == FeedthroughInputs::Scan {
                work::queries(blk.inputs.len());
            }
            for i in inputs.listed(blk_impl, j, blk.inputs.len()) {
                dag.add_edge(blk.inputs[i], y);
            }
        }
    }

    dag
}
