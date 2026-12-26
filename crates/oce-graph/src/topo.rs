//! BUILD steps 2–3 — algebraic-loop **hard rejection** (`01` §5) and the deterministic Kahn
//! topological sort (`01` §6). Per **D6** these are own Kahn implementations with a
//! declaration-order tie-break: **selene-free** (no `selene-algorithms`, no `rayon`, no external
//! graph crate), `O(V + E)`, run entirely on flat arrays.
//!
//! Two sorts run in BUILD:
//! 1. **Connector-level** sort over the [`FeedthroughDag`] → `connector_order` (retained for trace
//!    tooling) and connector-level algebraic-loop rejection with fine-grained diagnostics.
//! 2. **Block-level** sort over the *emit-before* graph → the frozen `order` the tick iterates.
//!    Block A precedes block B iff an output of A drives an input that B **reads at emit time**
//!    (every input for `[A]` blocks; only feedthrough inputs for `[S]` blocks — a loop-breaker's
//!    cut input is read only by the deferred state update, never at emit). Because the engine fires
//!    a block *atomically* (one `emit` call produces all its outputs, `01` §9), a cycle in this
//!    graph is a **block-granularity algebraic loop** — unschedulable by single-pass firing even
//!    when the connector graph is acyclic (a block output that feeds a path back to an input the
//!    block reads but that output does not depend on, as with a multi-element routing block, a
//!    multi-output matrix reduction or a proportional-only reset PID's `trigger`). It is rejected,
//!    not silently mis-ordered.
//!
//! # What decides the order
//!
//! A schedule is recorded: it is in golden files, compiled programs, identities and snapshots. So
//! what decides it is a contract, and it is one thing in each sort: **the next vertex is, of all
//! those whose predecessors have all been emitted, the one with the lowest key.** The key of a
//! connector is its block's declaration order, then its own, then its id; the key of a block is
//! its declaration order, then its id. The ids are unique, so no two keys are equal.
//!
//! Nothing else can move the order, because which vertices are ready depends only on which have
//! been emitted: not the order the connections are stored in, not the order the edges were added
//! or are followed in, not an edge given twice (it counts twice in the in-degree and is followed
//! twice), and not the form the graph is held in.
//!
//! [`compile`](crate::compile) sorts a graph in which the edges of a dense block pass through a
//! **hub** (`build.rs`). A hub is not a connector: it has no key, never enters the ready set and is
//! never emitted. It opens inside the step that emits the last input of its block, and gives each
//! output it leads to the one in-edge that stood for all of them. In the listed graph that same
//! step removes the last of those edges. So the ready set is the same before every step, and with
//! it the order; when the sort stops short, what is left is the same too.
//!
//! The words of a loop error follow from the cycle [`first_cycle`] finds, a depth-first walk that
//! always goes to the lowest-keyed successor it has not finished. That is again a rule about which
//! connectors lead to which, and the walk reads the outputs behind a hub as successors of the input
//! it stands on, so it names the same connectors in the same order in either form.
//!
//! # Cost
//!
//! Both sorts take `O(E + V log V)` and the walk `O(E log E)`, for the `V` vertices and `E` edges of
//! the graph in the form given, and allocate `O(V + E)`. In the form `compile` sorts, `V` and `E`
//! grow with the model's connectors, blocks and connections (`build.rs`).

use alloc::collections::BinaryHeap;
use alloc::{boxed::Box, format, string::ToString, vec, vec::Vec};
use core::cmp::Reverse;

use oce_blocks::{Block, BlockKind, EventInputRole};
use oce_model::{BlockId, ConnectorId, Model};

use crate::build::FeedthroughDag;
use crate::{BuildError, ConnectorPath, Schedule, work};

/// Tie-break key for a connector: its owning block's declaration order, then the connector's own
/// declaration order (`01` §6.2). Combined with the unique `ConnectorId` final tie-break in the
/// ready set, this is a strict total order — the foundation of the byte-identical schedule (D6).
fn decl_key(model: &Model, c: ConnectorId) -> (u32, u32) {
    let conn = &model.connectors[c.0 as usize];
    (
        model.blocks[conn.block.0 as usize].decl_order,
        conn.decl_order,
    )
}

/// Min-first ready set: pops the entry with the smallest `(key, id)`. A binary heap — **not** a
/// FIFO — so that among all simultaneously-ready vertices the sort always pops the lowest key
/// first. That single choice makes the schedule deterministic across equivalent models (§6.2
/// req 1); a FIFO would leak edge-insertion order into the schedule. `id` (the dense, unique vertex
/// index) is the final tie-break, so the order is total even when `key` values collide.
struct MinReady<K: Ord> {
    heap: BinaryHeap<Reverse<(K, u32)>>,
}

impl<K: Ord> MinReady<K> {
    fn with_capacity(n: usize) -> Self {
        Self {
            heap: BinaryHeap::with_capacity(n),
        }
    }

    fn push(&mut self, id: u32, key: K) {
        self.heap.push(Reverse((key, id)));
    }

    fn pop_min(&mut self) -> Option<u32> {
        self.heap.pop().map(|Reverse((_, id))| id)
    }
}

/// BUILD steps 2–3: produce the frozen [`Schedule`]. Runs the connector-level Kahn sort (for
/// `connector_order` + connector-level loop rejection) then the block-level Kahn sort (for the
/// tick `order` + block-granularity loop rejection).
///
/// `dag` is `model`'s own graph ([`build_feedthrough_dag`](crate::build_feedthrough_dag)): both
/// sorts read it, the block-level one for the inputs a stateful block reads when it fires. The
/// order in which its edges were added does not reach the result.
///
/// # Errors
/// [`BuildError::AlgebraicLoop`] if the connector feedthrough graph has a cycle no loop-breaker
/// cuts; [`BuildError::BlockAlgebraicLoop`] if the connector graph is acyclic but atomic block
/// firing still cannot schedule it (mixed-feedthrough multi-output feedback).
pub fn topo_sort(
    dag: &FeedthroughDag,
    model: &Model,
    blocks: &[Box<dyn Block>],
) -> Result<Schedule, BuildError> {
    let connector_order = connector_order_kahn(dag, model, blocks)?;
    let order = block_order_kahn(dag, model, blocks)?;
    // `driver_of` (the gather/alias map) is a separate BUILD step filled by `compile`; the sort
    // itself produces only the orderings.
    Ok(Schedule {
        order,
        connector_order,
        driver_of: Vec::new(),
        events: crate::EventPlan::default(),
    })
}

/// Connector-level Kahn sort over the direct-feedthrough DAG. Returns the connector evaluation
/// order, or [`BuildError::AlgebraicLoop`] if a feedthrough cycle remains (emitted `< n`).
fn connector_order_kahn(
    dag: &FeedthroughDag,
    model: &Model,
    blocks: &[Box<dyn Block>],
) -> Result<Vec<ConnectorId>, BuildError> {
    let mut indeg = dag.indeg.clone();
    let mut ready = MinReady::with_capacity(dag.n);
    for (v, &d) in indeg.iter().enumerate().take(dag.n) {
        if d == 0 {
            ready.push(v as u32, decl_key(model, ConnectorId(v as u32)));
        }
    }

    let mut order = Vec::with_capacity(dag.n);
    // The connector just emitted, then each hub it opens: a hub's edges are followed in the same
    // step, before the next connector is taken from the ready set.
    let mut settled = Vec::new();
    while let Some(v) = ready.pop_min() {
        order.push(ConnectorId(v));
        settled.push(ConnectorId(v));
        while let Some(u) = settled.pop() {
            work::steps(1 + dag.succ[u.0 as usize].len());
            for &w in &dag.succ[u.0 as usize] {
                let d = &mut indeg[w.0 as usize];
                *d -= 1;
                if *d == 0 {
                    if dag.is_hub(w) {
                        settled.push(w);
                    } else {
                        ready.push(w.0, decl_key(model, w));
                    }
                }
            }
        }
    }

    if order.len() < dag.n {
        let in_residual: Vec<bool> = indeg.iter().map(|&d| d > 0).collect();
        let succ: Vec<Vec<u32>> = dag
            .succ
            .iter()
            .map(|s| s.iter().map(|c| c.0).collect())
            .collect();
        let cycle = first_cycle(dag.n, &succ, &in_residual, |v| {
            (decl_key(model, ConnectorId(v)), v)
        });
        let event_inputs = event_inputs_of(&cycle, model, blocks);
        let members = cycle
            .into_iter()
            .map(|v| connector_path(model, ConnectorId(v)))
            .collect();
        return Err(BuildError::AlgebraicLoop {
            members,
            event_inputs,
        });
    }

    Ok(order)
}

/// Block-level Kahn sort over the *emit-before* graph (block A → block B iff an output of A drives
/// an input that B reads at emit time). Returns the atomic-firing block order, or
/// [`BuildError::BlockAlgebraicLoop`] if the graph is cyclic (unschedulable by single-pass firing).
///
/// Block B reads an input when it emits if B is `[A]` (every input, an output-less sink's
/// included), or if the input feeds through to some output of B. A fully-cut input of an `[S]` block
/// (a loop-breaker's) is read only by the deferred state update, so it imposes no order. The
/// connector graph already holds the second answer: every edge out of an input connector is a
/// feedthrough edge of its block, because a connection leads from an output.
fn block_order_kahn(
    dag: &FeedthroughDag,
    model: &Model,
    blocks: &[Box<dyn Block>],
) -> Result<Vec<BlockId>, BuildError> {
    let nb = model.blocks.len();
    let mut succ: Vec<Vec<u32>> = vec![Vec::new(); nb];
    let mut indeg = vec![0u32; nb];
    for conn in &model.connections {
        work::steps(1);
        let producer = model.connectors[conn.from.0 as usize].block.0;
        let consumer = model.connectors[conn.to.0 as usize].block.0;
        let algebraic = blocks[consumer as usize].kind() == BlockKind::Algebraic;
        if !algebraic && dag.succ[conn.to.0 as usize].is_empty() {
            continue; // a fully-cut input creates no emit-before dependency (loop-breaker path).
        }
        succ[producer as usize].push(consumer);
        indeg[consumer as usize] += 1;
    }

    let mut ready = MinReady::with_capacity(nb);
    for (b, &d) in indeg.iter().enumerate() {
        if d == 0 {
            ready.push(b as u32, model.blocks[b].decl_order);
        }
    }

    let mut order = Vec::with_capacity(nb);
    while let Some(b) = ready.pop_min() {
        order.push(BlockId(b));
        work::steps(1 + succ[b as usize].len());
        for &c in &succ[b as usize] {
            indeg[c as usize] -= 1;
            if indeg[c as usize] == 0 {
                ready.push(c, model.blocks[c as usize].decl_order);
            }
        }
    }

    if order.len() < nb {
        let in_residual: Vec<bool> = indeg.iter().map(|&d| d > 0).collect();
        let members = first_cycle(nb, &succ, &in_residual, |b| {
            (model.blocks[b as usize].decl_order, b)
        })
        .into_iter()
        .map(|b| block_path(model, BlockId(b)))
        .collect();
        return Err(BuildError::BlockAlgebraicLoop { members });
    }

    Ok(order)
}

/// The connectors of `cycle` that are event inputs of their block, in cycle order, each with its
/// role ([`Block::event_input_role`]).
fn event_inputs_of(
    cycle: &[u32],
    model: &Model,
    blocks: &[Box<dyn Block>],
) -> Vec<(ConnectorPath, EventInputRole)> {
    // Every input connector's port in its block. A cycle can enter one wide block by each of its
    // inputs, so finding each in the block's list on its own would be quadratic.
    let mut port = vec![None; model.connectors.len()];
    for (block, instance) in model.blocks.iter().enumerate() {
        for (index, input) in instance.inputs.iter().enumerate() {
            // The first port that lists the connector in the block that owns it: another block of
            // a graph built by hand can list it too, at a port the owner does not have.
            let v = input.0 as usize;
            let owner = model.connectors.get(v).map(|c| c.block.0 as usize);
            if owner == Some(block) {
                port[v].get_or_insert(index as u32);
            }
        }
    }
    cycle
        .iter()
        .filter_map(|&v| {
            let block = model.connectors[v as usize].block.0 as usize;
            let role = blocks[block].event_input_role(port[v as usize]? as usize)?;
            Some((connector_path(model, ConnectorId(v)), role))
        })
        .collect()
}

/// Find one concrete directed cycle within the residual induced subgraph of `succ`,
/// deterministically: the walk is depth-first, its roots are visited in `key` order, and from each
/// vertex it goes to the lowest-keyed successor it has not finished, so the same graph always
/// reports the same cycle (§5 req 4). A residual subgraph (every member retains an unmet in-edge
/// from another member) always contains a reachable cycle, so the back-edge search succeeds. Shared
/// by both the connector-level and block-level loop diagnostics.
///
/// `n` counts the vertices that have a key. Those from `n` up are hubs: a vertex that leads to one
/// has the hub's own successors for successors, and the hub is never a root, a member or a step.
///
/// The successors of a hub are sorted once and passed once, however many vertices lead to it. A
/// vertex the walk has finished stays finished, so the finished ones at the front of a list are
/// passed for every vertex that reads it, and where one reader stopped is where the next goes on.
fn first_cycle<K: Ord>(
    n: usize,
    succ: &[Vec<u32>],
    in_set: &[bool],
    key: impl Fn(u32) -> K,
) -> Vec<u32> {
    let is_hub = |v: u32| v as usize >= n;
    // Residual successors of each residual vertex, sorted by key for a deterministic walk, then
    // the hubs it leads to.
    let succ_sorted: Vec<Vec<u32>> = succ
        .iter()
        .zip(in_set)
        .map(|(successors, &residual)| {
            if !residual {
                return Vec::new();
            }
            work::steps(1 + successors.len());
            let mut s: Vec<u32> = successors
                .iter()
                .copied()
                .filter(|&w| in_set[w as usize])
                .collect();
            s.sort_by_key(|&w| (is_hub(w), (!is_hub(w)).then(|| key(w))));
            s
        })
        .collect();

    let mut roots: Vec<u32> = (0..n as u32).filter(|&v| in_set[v as usize]).collect();
    roots.sort_by_key(|&v| key(v));

    const WHITE: u8 = 0;
    const GRAY: u8 = 1;
    const BLACK: u8 = 2;
    let mut color = vec![WHITE; n];
    let mut pos_in_stack = vec![usize::MAX; n];
    // For each list of `succ_sorted`, how many vertices at its front are finished (BLACK).
    let mut passed = vec![0usize; succ.len()];

    for &root in &roots {
        if color[root as usize] != WHITE {
            continue;
        }
        // Iterative DFS (no recursion: large tangles must not overflow the stack);
        // `pos_in_stack` maps a gray vertex to its place in the stack.
        let mut stack: Vec<u32> = Vec::new();
        color[root as usize] = GRAY;
        pos_in_stack[root as usize] = 0;
        stack.push(root);
        while let Some(&u) = stack.last() {
            // The lowest-keyed unfinished successor of `u`: of its own list, and of its hubs'.
            let mut next: Option<(K, u32)> = None;
            let hubs = succ_sorted[u as usize].iter().rev().copied();
            for list in core::iter::once(u).chain(hubs.take_while(|&w| is_hub(w))) {
                work::steps(1);
                let front = &mut passed[list as usize];
                while let Some(&w) = succ_sorted[list as usize].get(*front)
                    && !is_hub(w)
                {
                    if color[w as usize] != BLACK {
                        let candidate = key(w);
                        if next.as_ref().is_none_or(|(best, _)| candidate < *best) {
                            next = Some((candidate, w));
                        }
                        break;
                    }
                    work::steps(1);
                    *front += 1;
                }
            }
            match next {
                Some((_, w)) if color[w as usize] == GRAY => {
                    // Back edge u → w: the cycle is the live stack from w through u.
                    return stack.split_off(pos_in_stack[w as usize]);
                }
                Some((_, w)) => {
                    color[w as usize] = GRAY;
                    pos_in_stack[w as usize] = stack.len();
                    stack.push(w);
                }
                None => {
                    color[u as usize] = BLACK;
                    stack.pop();
                }
            }
        }
    }

    // Unreachable for a genuine residual set; return the residual as a defensive, non-panicking
    // fallback so BUILD never aborts without a diagnostic.
    roots
}

/// Render a connector for diagnostics: its authored identity ([`oce_model::Connector::iri`]) when
/// the graph carries one, otherwise — hand-built unnamed graphs — the block class IRI and dense
/// ids: `<class-iri>#b<block>.<dir>#c<conn>`.
pub(crate) fn connector_path(model: &Model, c: ConnectorId) -> ConnectorPath {
    let conn = &model.connectors[c.0 as usize];
    if let Some(iri) = &conn.iri {
        return ConnectorPath(iri.to_string());
    }
    let class = &model.blocks[conn.block.0 as usize].class_iri;
    let dir = if matches!(conn.dir, oce_model::Dir::In) {
        "in"
    } else {
        "out"
    };
    let block = conn.block.0;
    let cid = c.0;
    ConnectorPath(format!("{class}#b{block}.{dir}#c{cid}"))
}

/// Render a block for block-granularity diagnostics: its authored identity
/// ([`oce_model::BlockInstance::instance_iri`]) when the graph carries one, otherwise
/// `<class-iri>#b<block>`.
pub(crate) fn block_path(model: &Model, b: BlockId) -> ConnectorPath {
    let block = &model.blocks[b.0 as usize];
    if let Some(iri) = &block.instance_iri {
        return ConnectorPath(iri.to_string());
    }
    let class = &block.class_iri;
    let id = b.0;
    ConnectorPath(format!("{class}#b{id}"))
}
