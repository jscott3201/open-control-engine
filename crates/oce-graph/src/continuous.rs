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
//! One pass of Tarjan's algorithm, iterative (a model is hostile input: no recursion), over an
//! implicit graph: the connection edges are a compressed adjacency built once, and a block's
//! internal edges are enumerated by asking [`Block::feeds_through`] while the search stands on one
//! of its inputs. Every vertex is entered once and every edge followed once, so the pass costs
//! `O(connectors + connections + Σ inputs × outputs)`, the last term being the
//! [`Block::feeds_through`] queries [`compile`](crate::compile) already makes for the same blocks.
//! The cycle reported for BUILD is one breadth-first search inside the loop's component, of the
//! same order. A model with no state-edge class allocates nothing here. Otherwise the pass
//! allocates seven buffers, each sized once: the adjacency's offsets (`connectors + 1` words of
//! 4 bytes) and targets (one per Real connection), each connector's port index, discovery index
//! and low link, and the component and call stacks (one and two words per connector), so about
//! 32 bytes per connector and 4 per connection.
//!
//! # Determinism
//!
//! The adjacency of an output lists the inputs it drives in ascending connector id, built from the
//! driver table and never from the connections' stored order, and a block's outputs are tried in
//! port order. The component partition does not depend on any order; the reported loop is the one
//! through the state edge of the block first in declaration order, and its cycle is the shortest
//! path back, found by a breadth-first search over the same ordered successors. So one model
//! names one cycle on every run and target.

use alloc::{boxed::Box, vec, vec::Vec};

use oce_blocks::Block;
use oce_model::{BlockId, ConnectorId, Dir, Model, ValueType};

/// The classes with a state edge, each from input port 0 (`u`) to output port 0 (`y`): the
/// continuous classes without feedthrough on that path (audit §3b). `MovingAverage` declares the
/// pair as feedthrough too until its block-wise hold lands (`FT-EXTRA`), so a loop through it is
/// still refused first as an algebraic loop.
const STATE_EDGE_CLASSES: [&str; 2] = ["CDL.Reals.IntegratorWithReset", "CDL.Reals.MovingAverage"];

/// The `(input, output)` port pair of every state edge: `u` and `y`.
const STATE_EDGE_PORTS: (usize, usize) = (0, 0);

/// The namespace whose classes contribute no feedthrough edge (§8, rule 2).
const DISCRETE_NAMESPACE: &str = "CDL.Discrete.";

#[cfg(test)]
std::thread_local! {
    /// Successor steps the searches on this thread have taken, in test builds only: the counted
    /// work `tests/continuous_loop_work.rs` holds to a bound linear in the model.
    pub(crate) static STEPS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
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
    if !blocks
        .iter()
        .any(|block| state_edge(block.as_ref()).is_some())
    {
        return None;
    }
    let n = model.connectors.len();
    // Indices are `u32` below `DONE`; no model reaches that many connectors (its connector arena
    // alone would be over 500 GiB), and one that did could not be indexed by `ConnectorId`.
    if n >= DONE as usize || driver_of.len() != n || blocks.len() != model.blocks.len() {
        return None;
    }
    let graph = RealGraph::new(model, blocks, driver_of);
    let mut search = Search::new(n);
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
            (Some(left), Some(right)) if left == right
        );
        if on_a_loop && best.is_none_or(|(best_key, _, _)| key < best_key) {
            best = Some((key, u, y));
        }
    }
    best.map(|((_, b), u, y)| (BlockId(b), u, y))
}

/// The Real graph of §8 with its connection edges in compressed form; block edges are asked of
/// the blocks as the search reaches them.
struct RealGraph<'a> {
    model: &'a Model,
    blocks: &'a [Box<dyn Block>],
    /// `targets[start[c]..start[c + 1]]` are the Real inputs output `c` drives, ascending by id.
    start: Vec<u32>,
    targets: Vec<u32>,
    /// The port index of each input connector in its block (0 for an output).
    port: Vec<u32>,
}

impl<'a> RealGraph<'a> {
    fn new(model: &'a Model, blocks: &'a [Box<dyn Block>], driver_of: &[ConnectorId]) -> Self {
        let n = model.connectors.len();
        let mut port = vec![0u32; n];
        for instance in &model.blocks {
            for (index, input) in instance.inputs.iter().enumerate() {
                if let Some(slot) = port.get_mut(input.0 as usize) {
                    *slot = index_u32(index);
                }
            }
        }
        // The driver of each Real input that a Real output drives, or none.
        let real = |c: usize| {
            model
                .connectors
                .get(c)
                .is_some_and(|connector| connector.value_type == ValueType::Real)
        };
        let driver = |input: usize| -> Option<usize> {
            let from = driver_of[input].0 as usize;
            (from != input && real(input) && real(from)).then_some(from)
        };
        // Counting sort by driver, in place: `start[c + 1]` counts the inputs `c` drives, prefix
        // sums turn it into the end of `c`'s list, and shifting by one makes `start[c]` that end.
        // Filling the inputs in descending id order, each at its driver's end less one, leaves
        // every list ascending and `start[c]` its beginning (`start[n]` is the total).
        let mut start = vec![0u32; n + 1];
        for input in 0..n {
            if let Some(from) = driver(input) {
                start[from + 1] += 1;
            }
        }
        for c in 0..n {
            start[c + 1] += start[c];
        }
        let mut targets = vec![0u32; start[n] as usize];
        for c in 0..n {
            start[c] = start[c + 1];
        }
        for input in (0..n).rev() {
            if let Some(from) = driver(input) {
                start[from] -= 1;
                targets[start[from] as usize] = index_u32(input);
            }
        }
        Self {
            model,
            blocks,
            start,
            targets,
            port,
        }
    }

    /// The successor of `v` at `cursor`, advancing the cursor past it, or `None` when `v` has no
    /// further successor.
    fn successor(&self, v: u32, cursor: &mut u32) -> Option<u32> {
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + 1));
        let connector = &self.model.connectors[v as usize];
        if connector.value_type != ValueType::Real {
            return None;
        }
        match connector.dir {
            Dir::Out => {
                let at = self.start[v as usize].checked_add(*cursor)?;
                if at < self.start[v as usize + 1] {
                    *cursor += 1;
                    Some(self.targets[at as usize])
                } else {
                    None
                }
            }
            Dir::In => {
                let b = connector.block.0 as usize;
                let instance = &self.model.blocks[b];
                let block = self.blocks[b].as_ref();
                let input = self.port[v as usize] as usize;
                let discrete = is_discrete(block);
                let state = state_edge(block);
                while let Some(&output) = instance.outputs.get(*cursor as usize) {
                    let j = *cursor as usize;
                    *cursor += 1;
                    if self.model.connectors[output.0 as usize].value_type != ValueType::Real {
                        continue;
                    }
                    let feeds = !discrete && block.feeds_through(input, j);
                    if feeds || state == Some((input, j)) {
                        return Some(output.0);
                    }
                }
                None
            }
        }
    }
}

/// Tarjan's strongly connected components, iterative, over vertex ids `0..n`.
struct Search {
    /// Discovery index; [`UNVISITED`] before, [`DONE`] once the vertex's component is complete.
    index: Vec<u32>,
    /// Low link while searching; the component id (its root's discovery index) once done.
    low: Vec<u32>,
    /// Vertices whose component is not yet complete, in discovery order.
    stack: Vec<u32>,
    /// The call stack: a vertex and the cursor of its next successor.
    calls: Vec<(u32, u32)>,
    next: u32,
}

impl Search {
    fn new(n: usize) -> Self {
        Self {
            index: vec![UNVISITED; n],
            low: vec![0; n],
            stack: Vec::with_capacity(n),
            calls: Vec::with_capacity(n),
            next: 0,
        }
    }

    fn enter(&mut self, v: u32) {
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
    /// breadth-first search from `y` inside that component until it reaches `u`. Reuses the
    /// search's buffers: `index` becomes each reached vertex's predecessor and `stack` the queue.
    fn cycle(&mut self, graph: &RealGraph<'_>, u: u32, y: u32) -> Vec<ConnectorId> {
        let component = self.low[u as usize];
        self.index.fill(UNVISITED);
        self.stack.clear();
        self.index[y as usize] = y;
        self.stack.push(y);
        let mut head = 0;
        while let Some(&v) = self.stack.get(head) {
            head += 1;
            if v == u {
                break;
            }
            let mut cursor = 0;
            while let Some(w) = graph.successor(v, &mut cursor) {
                if self.low[w as usize] == component && self.index[w as usize] == UNVISITED {
                    self.index[w as usize] = v;
                    self.stack.push(w);
                }
            }
        }
        // Walk the predecessors back from `u` to `y`: that is the path in reverse.
        self.stack.clear();
        let mut v = u;
        while v != y {
            self.stack.push(v);
            match self.index.get(v as usize) {
                Some(&previous) if previous != UNVISITED => v = previous,
                // Unreachable inside one component; stop rather than loop.
                _ => break,
            }
        }
        self.stack.push(y);
        // The cycle from `u`: `u`, then the path from `y` forward, which is the walk reversed
        // without its first entry.
        let mut cycle = Vec::with_capacity(self.stack.len());
        cycle.push(ConnectorId(u));
        cycle.extend(self.stack[1..].iter().rev().map(|&c| ConnectorId(c)));
        cycle
    }
}

/// An index into an arena whose length was checked to fit below [`DONE`].
fn index_u32(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(UNVISITED)
}
