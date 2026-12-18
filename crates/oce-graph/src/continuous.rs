//! BUILD's continuous-loop refusal (issue #1208; `docs/design/block-wise-hold.md` §8,
//! which the CDL semantics audit's §3b binds).
//!
//! Until the engine solves loops closed through continuous blocks, a model whose feedback passes
//! through the state of one is refused at load. The graph is the one the note defines:
//!
//! - its vertices are the model's connectors; only the Real ones carry edges;
//! - every connection between two Real connectors is an edge;
//! - every `(input, output)` pair of Real connectors of one block for which
//!   [`Block::feeds_through`] is true is an edge, **except in the `CDL.Discrete.*` classes**, whose
//!   declared feedthrough is a sample, not a continuous dependence;
//! - the **state edge** `u → y` of `CDL.Reals.IntegratorWithReset` and of `CDL.Reals.MovingAverage`
//!   is an edge.
//!
//! A strongly connected component that holds a state edge is a **continuous loop**. Boolean and
//! Integer connectors carry no edge, so a loop through a comparison or a `Logical.Pre` is not
//! one, and a loop through any `CDL.Discrete.*` block (`UnitDelay`, `ZeroOrderHold`, a sampler)
//! is a sampled loop the engine runs.
//!
//! # Cost
//!
//! One pass of Tarjan's algorithm, iterative (a model is hostile input: no recursion), over the
//! graph **reversed**, which has the same strongly connected components. Reversed, an input has
//! one successor, the output that drives it (read from the driver table), and an output's
//! successors are the inputs of its block that feed through to it, read from the block's
//! [`Block::feedthrough_inputs`] description instead of asking [`Block::feeds_through`] of every
//! `(input, output)` pair: a wide routing block (`CDL.Routing.RealExtractSignal` with `nin = nout
//! = n`) has `n²` pairs but `n` edges. An output every input feeds through to
//! ([`FeedthroughInputs::All`]) reaches its block's inputs through one extra vertex per block, its
//! **hub**, so a wide block that is dense (`CDL.Reals.Sort`, `n` inputs to each of `n` outputs)
//! costs `2n` steps, not `n²`.
//!
//! Every vertex is entered once and every edge followed once, so the pass costs
//! `O(connectors + blocks + Σ listed inputs + Σ scanned pairs)`: the listed inputs are those the
//! outputs' [`FeedthroughInputs::Strided`] descriptions name, and the scanned pairs are, for each
//! output answering [`FeedthroughInputs::Scan`], its block's input count. Every registry class
//! whose port count a parameter sets answers a description whose listed inputs sum to at most its
//! inputs plus outputs, and every class that answers `Scan` has a fixed port count, so for a model
//! of registry blocks, which is every model a compiled-schedule blob can carry, the pass is linear
//! in connectors plus blocks. The cycle reported for BUILD is one breadth-first search inside the
//! loop's component, of the same order. A model with no state-edge class allocates nothing here.
//! Otherwise the pass allocates five buffers, each sized once: each output's port index (4 bytes
//! per connector), and over the connectors and the hubs, each vertex's discovery index and low
//! link and the component and call stacks (4, 4, 4 and 8 bytes per vertex), so 24 bytes per
//! connector and 20 per block.
//!
//! # Determinism
//!
//! An input's one successor is its driver; an output's successors are the state edge's input
//! first, then its feedthrough inputs in ascending port order (or its block's hub, whose
//! successors are the block's inputs in port order), none of them read from the connections'
//! stored order. The component partition does not depend on any order; the reported loop is the
//! one through the state edge of the block first in declaration order, and its cycle is the
//! shortest path back, found by a breadth-first search over the same ordered successors. So one
//! model names one cycle on every run and target.

use alloc::{boxed::Box, vec, vec::Vec};

use oce_blocks::{Block, FeedthroughInputs};
use oce_model::{BlockId, ConnectorId, Dir, Model, ValueType};

/// The classes with a state edge, each from input port 0 (`u`) to output port 0 (`y`): the
/// continuous classes without feedthrough on that path (audit §3b). `MovingAverage` declares the
/// pair as feedthrough too until its block-wise hold lands (`FT-EXTRA`), so a loop through it is
/// still refused first as an algebraic loop. The edge is read from the class, never from
/// [`Block::feeds_through`], so it stays when that feedthrough goes.
const STATE_EDGE_CLASSES: [&str; 2] = ["CDL.Reals.IntegratorWithReset", "CDL.Reals.MovingAverage"];

/// The `(input, output)` port pair of every state edge: `u` and `y`.
const STATE_EDGE_PORTS: (usize, usize) = (0, 0);

/// The namespace whose classes contribute no feedthrough edge (§8, rule 2).
const DISCRETE_NAMESPACE: &str = "CDL.Discrete.";

#[cfg(test)]
std::thread_local! {
    /// The units of work the searches on this thread have done, in test builds only: every pass
    /// over a buffer, every vertex entered, completed or dequeued, every successor step, every
    /// input a hub lists and every [`Block::feeds_through`] query a scan makes. The counted work
    /// `tests/continuous_loop_work.rs` holds to a bound linear in the model.
    pub(crate) static STEPS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    /// The units past which a search on this thread panics, in test builds only: a test arms it
    /// at its linear bound, so a search that is not linear fails at once instead of running for
    /// hours on a wide block.
    pub(crate) static BUDGET: core::cell::Cell<usize> = const { core::cell::Cell::new(usize::MAX) };
}

/// Count `units` of work against `STEPS`, and panic past `BUDGET` (test builds only; nothing
/// otherwise).
#[inline]
fn work(units: usize) {
    #[cfg(test)]
    {
        let steps = STEPS.with(|steps| {
            let total = steps.get().saturating_add(units);
            steps.set(total);
            total
        });
        let budget = BUDGET.with(core::cell::Cell::get);
        assert!(
            steps <= budget,
            "the continuous-loop search passed its budget of {budget} units"
        );
    }
    #[cfg(not(test))]
    let _ = units;
}

/// A vertex not yet entered by the search.
const UNVISITED: u32 = u32::MAX;
/// A vertex whose component is complete; its low link then holds the component's id.
const DONE: u32 = u32::MAX - 1;

/// The state edge of `block`'s class, as `(input port, output port)`, or `None` for a class
/// without one. Read from the block's own signature, so it names the class whatever IRI the model
/// spells it with.
pub(crate) fn state_edge(block: &dyn Block) -> Option<(usize, usize)> {
    STATE_EDGE_CLASSES
        .contains(&block.signature().class_path)
        .then_some(STATE_EDGE_PORTS)
}

/// Whether `block`'s class is in the `CDL.Discrete` namespace.
fn is_discrete(block: &dyn Block) -> bool {
    block.signature().class_path.starts_with(DISCRETE_NAMESPACE)
}

/// One continuous loop: the block whose state edge it closes through, and, when asked for, a
/// cycle through that edge.
pub(crate) struct ContinuousLoop {
    /// The state-edge block of the loop that is first in declaration order (then by id).
    pub(crate) block: BlockId,
    /// The connectors of the shortest cycle through `block`'s state edge, in cycle order, starting
    /// at its input `u` and then its output `y`; empty unless the caller asked for it.
    pub(crate) cycle: Vec<ConnectorId>,
}

/// The first continuous loop of `model`, or `None` when it has none.
///
/// `blocks[i]` is the resolved block of `BlockId(i)` and `driver_of` the gather map
/// ([`crate::build_driver_of`]): `driver_of[input]` is the output a connection drives it from, or
/// the input itself. The model is validated (dense ids, typed connections), as for
/// [`compile`](crate::compile). With `want_cycle` false the cycle is not searched for, which is
/// what the blob decoder needs. Never panics on such a model.
pub(crate) fn find(
    model: &Model,
    blocks: &[Box<dyn Block>],
    driver_of: &[ConnectorId],
    want_cycle: bool,
) -> Option<ContinuousLoop> {
    work(blocks.len());
    if !blocks
        .iter()
        .any(|block| state_edge(block.as_ref()).is_some())
    {
        return None;
    }
    let n = model.connectors.len();
    // Vertex ids are `u32` below `DONE`, the connectors then one hub per block; no model reaches
    // that many (its connector arena alone would be over 500 GiB), and one that did could not be
    // indexed by `ConnectorId`.
    let vertices = n.checked_add(model.blocks.len())?;
    if vertices >= DONE as usize || driver_of.len() != n || blocks.len() != model.blocks.len() {
        return None;
    }
    let graph = RealGraph::new(model, blocks, driver_of);
    let mut search = Search::new(vertices);
    work(n);
    for root in 0..n {
        if search.index[root] == UNVISITED {
            search.component_from(&graph, index_u32(root));
        }
    }
    let (block, u, y) = first_state_edge_on_a_loop(model, blocks, &search.low)?;
    let cycle = if want_cycle {
        search.cycle(&graph, u, y)
    } else {
        Vec::new()
    };
    Some(ContinuousLoop { block, cycle })
}

/// The state edge `(block, u, y)` that lies inside one component, for the block first in
/// declaration order (then by id), or `None`. `component` is each vertex's component id.
fn first_state_edge_on_a_loop(
    model: &Model,
    blocks: &[Box<dyn Block>],
    component: &[u32],
) -> Option<(BlockId, u32, u32)> {
    work(blocks.len());
    let mut best: Option<((u32, u32), u32, u32)> = None;
    for (b, (instance, block)) in model.blocks.iter().zip(blocks).enumerate() {
        let Some((input, output)) = state_edge(block.as_ref()) else {
            continue;
        };
        let (Some(&u), Some(&y)) = (instance.inputs.get(input), instance.outputs.get(output))
        else {
            continue;
        };
        let (u, y) = (u.0, y.0);
        let key = (instance.decl_order, index_u32(b));
        let on_a_loop = matches!(
            (component.get(u as usize), component.get(y as usize)),
            (Some(left), Some(right)) if left == right && *left != UNVISITED
        );
        if on_a_loop && best.is_none_or(|(best_key, _, _)| key < best_key) {
            best = Some((key, u, y));
        }
    }
    best.map(|((_, b), u, y)| (BlockId(b), u, y))
}

/// The Real graph of §8, reversed: an input's successor is its driver, an output's are the inputs
/// its block feeds it from (and the state edge's input), and a hub's are its block's inputs. The
/// successors are computed as the search reaches them; only the outputs' port indices are stored.
struct RealGraph<'a> {
    model: &'a Model,
    blocks: &'a [Box<dyn Block>],
    driver_of: &'a [ConnectorId],
    /// The port index of each output connector in its block (0 for an input).
    port: Vec<u32>,
    /// The first hub vertex: block `b`'s hub is `hubs + b`, after every connector.
    hubs: u32,
}

impl<'a> RealGraph<'a> {
    fn new(model: &'a Model, blocks: &'a [Box<dyn Block>], driver_of: &'a [ConnectorId]) -> Self {
        let n = model.connectors.len();
        work(n);
        let mut port = vec![0u32; n];
        for instance in &model.blocks {
            work(1 + instance.outputs.len());
            for (index, output) in instance.outputs.iter().enumerate() {
                if let Some(slot) = port.get_mut(output.0 as usize) {
                    *slot = index_u32(index);
                }
            }
        }
        Self {
            model,
            blocks,
            driver_of,
            port,
            hubs: index_u32(n),
        }
    }

    fn is_hub(&self, v: u32) -> bool {
        v >= self.hubs
    }

    fn is_real(&self, c: u32) -> bool {
        self.model
            .connectors
            .get(c as usize)
            .is_some_and(|connector| connector.value_type == ValueType::Real)
    }

    /// The successor of `v` at `cursor`, advancing the cursor past it, or `None` when `v` has no
    /// further successor. A cursor starts at 0.
    fn successor(&self, v: u32, cursor: &mut u32) -> Option<u32> {
        work(1);
        if self.is_hub(v) {
            return self.hub_successor(v - self.hubs, cursor);
        }
        let connector = self.model.connectors.get(v as usize)?;
        if connector.value_type != ValueType::Real {
            return None;
        }
        match connector.dir {
            Dir::In => {
                // The one edge into an input, reversed: to the output that drives it.
                if *cursor != 0 {
                    return None;
                }
                *cursor = 1;
                let from = self.driver_of.get(v as usize)?.0;
                (from != v && self.is_real(from)).then_some(from)
            }
            Dir::Out => {
                let b = connector.block.0 as usize;
                self.output_successor(b, self.port[v as usize] as usize, cursor)
            }
        }
    }

    /// The successors of output `out` of block `b`, reversed edges into it: at cursor 0 the state
    /// edge's input when `out` is a state edge's output; from cursor 1 on, the inputs the block
    /// feeds `out` from, as its description lists them, or its hub for [`FeedthroughInputs::All`].
    /// A `CDL.Discrete` block contributes no feedthrough input.
    fn output_successor(&self, b: usize, out: usize, cursor: &mut u32) -> Option<u32> {
        let instance = self.model.blocks.get(b)?;
        let block = self.blocks.get(b)?.as_ref();
        if *cursor == 0 {
            *cursor = 1;
            let state_input = state_edge(block)
                .filter(|&(_, output)| output == out)
                .and_then(|(input, _)| instance.inputs.get(input))
                .filter(|input| self.is_real(input.0));
            if let Some(input) = state_input {
                return Some(input.0);
            }
        }
        if is_discrete(block) {
            return None;
        }
        let description = block.feedthrough_inputs(out);
        loop {
            let position = (*cursor - 1) as usize;
            let input = match description {
                FeedthroughInputs::All => {
                    if position > 0 {
                        return None;
                    }
                    *cursor += 1;
                    return Some(self.hubs + index_u32(b));
                }
                FeedthroughInputs::Strided { first, step, count } => {
                    // A zero step lists `first` once, however large `count` is.
                    if position >= count || (step == 0 && position > 0) {
                        return None;
                    }
                    first.checked_add(position.checked_mul(step)?)?
                }
                _ => {
                    if position >= instance.inputs.len() {
                        return None;
                    }
                    work(1);
                    if !block.feeds_through(position, out) {
                        *cursor += 1;
                        continue;
                    }
                    position
                }
            };
            *cursor += 1;
            // A listed input past the block's inputs ends the ascending list.
            let connector = instance.inputs.get(input)?;
            if self.is_real(connector.0) {
                return Some(connector.0);
            }
            work(1);
        }
    }

    /// The successors of block `b`'s hub: the block's Real inputs, in port order.
    fn hub_successor(&self, b: u32, cursor: &mut u32) -> Option<u32> {
        let inputs = &self.model.blocks.get(b as usize)?.inputs;
        while let Some(input) = inputs.get(*cursor as usize) {
            *cursor += 1;
            work(1);
            if self.is_real(input.0) {
                return Some(input.0);
            }
        }
        None
    }
}

/// Tarjan's strongly connected components, iterative, over vertex ids `0..n`.
struct Search {
    /// Discovery index; [`UNVISITED`] before, [`DONE`] once the vertex's component is complete.
    index: Vec<u32>,
    /// Low link while searching; the component id (its root's discovery index) once done;
    /// [`UNVISITED`] for a vertex never entered.
    low: Vec<u32>,
    /// Vertices whose component is not yet complete, in discovery order.
    stack: Vec<u32>,
    /// The call stack: a vertex and the cursor of its next successor.
    calls: Vec<(u32, u32)>,
    next: u32,
}

impl Search {
    fn new(n: usize) -> Self {
        work(2 * n);
        Self {
            index: vec![UNVISITED; n],
            low: vec![UNVISITED; n],
            stack: Vec::with_capacity(n),
            calls: Vec::with_capacity(n),
            next: 0,
        }
    }

    fn enter(&mut self, v: u32) {
        work(1);
        self.index[v as usize] = self.next;
        self.low[v as usize] = self.next;
        self.next += 1;
        self.stack.push(v);
        self.calls.push((v, 0));
    }

    /// Complete every component reachable from `root`, which is unvisited.
    fn component_from(&mut self, graph: &RealGraph<'_>, root: u32) {
        self.enter(root);
        while let Some(frame) = self.calls.last_mut() {
            let v = frame.0;
            if let Some(w) = graph.successor(v, &mut frame.1) {
                match self.index[w as usize] {
                    UNVISITED => self.enter(w),
                    DONE => {}
                    on_stack => {
                        let low = &mut self.low[v as usize];
                        *low = (*low).min(on_stack);
                    }
                }
                continue;
            }
            self.calls.pop();
            let low = self.low[v as usize];
            if low == self.index[v as usize] {
                // `v` is its component's root: the stack down to `v` is the component.
                while let Some(x) = self.stack.pop() {
                    work(1);
                    self.index[x as usize] = DONE;
                    self.low[x as usize] = low;
                    if x == v {
                        break;
                    }
                }
            }
            if let Some(&(parent, _)) = self.calls.last() {
                let parent_low = &mut self.low[parent as usize];
                *parent_low = (*parent_low).min(low);
            }
        }
    }

    /// The shortest cycle through the state edge `u → y`, both in one component: a
    /// breadth-first search of the reversed graph from `u` inside that component until it reaches
    /// `y`, which is the shortest path from `y` forward to `u`. A hub is a free step: the inputs
    /// it lists are one connector from the output that reached it, as if that output's block
    /// listed them itself, so it is expanded once, by the first (nearest) output to reach it, and
    /// never named. Reuses the search's buffers: `index` becomes each reached vertex's
    /// predecessor and `stack` the queue.
    fn cycle(&mut self, graph: &RealGraph<'_>, u: u32, y: u32) -> Vec<ConnectorId> {
        let component = self.low[u as usize];
        work(self.index.len());
        self.index.fill(UNVISITED);
        self.stack.clear();
        self.index[u as usize] = u;
        self.stack.push(u);
        let mut head = 0;
        while let Some(&v) = self.stack.get(head) {
            work(1);
            head += 1;
            if v == y {
                break;
            }
            let mut cursor = 0;
            while let Some(w) = graph.successor(v, &mut cursor) {
                if !graph.is_hub(w) {
                    self.reach(w, v, component);
                    continue;
                }
                if self.low[w as usize] != component || self.index[w as usize] != UNVISITED {
                    continue;
                }
                self.index[w as usize] = v;
                let mut listed = 0;
                while let Some(x) = graph.successor(w, &mut listed) {
                    self.reach(x, v, component);
                }
            }
        }
        // Walk the predecessors back from `y` to `u`: that is the path from `y` forward to `u`,
        // so the cycle is `u`, then the walk.
        let mut cycle = vec![ConnectorId(u)];
        let mut v = y;
        while v != u {
            work(1);
            cycle.push(ConnectorId(v));
            match self.index.get(v as usize) {
                Some(&previous) if previous != UNVISITED => v = previous,
                // Unreachable inside one component; stop rather than loop.
                _ => break,
            }
        }
        cycle
    }

    /// Queue `w`, reached from `from`, if it is in `component` and not yet reached.
    fn reach(&mut self, w: u32, from: u32, component: u32) {
        if self.low[w as usize] == component && self.index[w as usize] == UNVISITED {
            self.index[w as usize] = from;
            self.stack.push(w);
        }
    }
}

/// An index into an arena whose length was checked to fit below [`DONE`].
fn index_u32(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(UNVISITED)
}
