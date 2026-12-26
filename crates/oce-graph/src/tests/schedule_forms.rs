//! The schedule and every refusal are those of the graph asked pair by pair (issue #1222).
//!
//! [`compile`] reads a block's [`Block::feedthrough_inputs`] and passes the edges of a dense block
//! through a hub. A schedule is recorded in golden files, compiled programs, identities and
//! snapshots, so neither may move anything. The oracle here is the construction as it was before:
//! it asks [`Block::feeds_through`] of every `(input, output)` pair, lists every edge, picks the
//! next vertex by a scan, and walks an explicit successor list per vertex to name a loop. It never
//! reads a description and knows no hub. Both orders must be equal, and a refusal must be equal
//! word for word, over seeded random models:
//!
//! - of blocks whose feedthrough is a random table, described as every input, an ascending
//!   stride, or not at all, so that one block mixes the three;
//! - of registry blocks, the classes whose port count a parameter sets among them.
//!
//! The models have cycles at both levels, connections given twice, inputs with two drivers,
//! stateful blocks, and declaration orders that disagree with the ids and collide.

use super::continuous_loop_oracle::{Draw, random_model};
use super::topo_oracle::reference_block_order;
use super::*;

use oce_blocks::{EventInputRole, FeedthroughInputs};

use crate::topo::{block_path, connector_path};
use crate::topo_sort;

/// A block whose feedthrough is a table, one row per output, described as closely as the row
/// allows unless the row is one of `scanned`.
struct Described {
    feeds: Vec<Vec<bool>>,
    scanned: Vec<bool>,
    stateful: bool,
    /// The inputs with an event role, the role alternating by port.
    roles: Vec<bool>,
}

impl Block for Described {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature::new("test.Described", &[], &[], false);
        &SIG
    }
    fn kind(&self) -> BlockKind {
        if self.stateful {
            BlockKind::Stateful
        } else {
            BlockKind::Algebraic
        }
    }
    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        self.feeds[out_idx][in_idx]
    }
    fn feedthrough_inputs(&self, out_idx: usize) -> FeedthroughInputs {
        let row = &self.feeds[out_idx];
        let listed: Vec<usize> = (0..row.len()).filter(|&i| row[i]).collect();
        if self.scanned[out_idx] {
            return FeedthroughInputs::Scan;
        }
        if listed.len() == row.len() {
            return FeedthroughInputs::All;
        }
        let step = match listed.as_slice() {
            [] => return FeedthroughInputs::NONE,
            [only] => return FeedthroughInputs::single(*only),
            [first, second, ..] => second - first,
        };
        if listed.windows(2).any(|pair| pair[1] - pair[0] != step) {
            return FeedthroughInputs::Scan;
        }
        FeedthroughInputs::Strided {
            first: listed[0],
            step,
            count: listed.len(),
        }
    }
    fn event_input_role(&self, in_idx: usize) -> Option<EventInputRole> {
        self.roles[in_idx].then_some(if in_idx.is_multiple_of(2) {
            EventInputRole::Condition
        } else {
            EventInputRole::ResetValue
        })
    }
}

/// Two to twelve blocks of up to five inputs and outputs. A third of the outputs read every input,
/// a third read none or a random set, and the rest one stride; most inputs are driven from a block
/// declared earlier, the others from anywhere.
fn described_model(draw: &mut Draw) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let count = 2 + draw.below(11);
    // How often an input is driven from any block, out of 32: none in a third of the models.
    let backward = [0, 1, 6][draw.below(3)];
    for _ in 0..count {
        let (n_in, n_out) = (draw.below(6), draw.below(6));
        let stateful = draw.below(3) == 0;
        let (_, inputs, outputs) = b.block("test.Described", n_in, n_out, false, stateful);
        let feeds: Vec<Vec<bool>> = (0..n_out)
            .map(|_| match draw.below(3) {
                0 => vec![true; n_in],
                1 => {
                    let density = draw.below(4);
                    (0..n_in).map(|_| draw.below(4) < density).collect()
                }
                _ => {
                    let (first, step) = (draw.below(3), 1 + draw.below(3));
                    (0..n_in)
                        .map(|i| i >= first && (i - first).is_multiple_of(step))
                        .collect()
                }
            })
            .collect();
        *b.blocks.last_mut().unwrap() = Box::new(Described {
            feeds,
            scanned: outputs.iter().map(|_| draw.below(8) == 0).collect(),
            stateful,
            roles: inputs.iter().map(|_| draw.below(3) == 0).collect(),
        });
    }
    let all: Vec<ConnectorId> = b
        .model
        .blocks
        .iter()
        .flat_map(|k| k.outputs.clone())
        .collect();
    for block in 0..count {
        let earlier: Vec<ConnectorId> = b.model.blocks[..block]
            .iter()
            .flat_map(|k| k.outputs.clone())
            .collect();
        for input in b.model.blocks[block].inputs.clone() {
            let sources = if draw.below(32) < backward {
                &all
            } else {
                &earlier
            };
            if sources.is_empty() || draw.below(6) == 0 {
                continue; // left undriven: BUILD does not judge drivers
            }
            let from = sources[draw.below(sources.len())];
            b.connect(from, input);
            match draw.below(12) {
                0 => b.connect(from, input),
                1 => b.connect(sources[draw.below(sources.len())], input),
                _ => {}
            }
        }
    }
    // Declaration orders apart from the ids, some of them equal.
    for block in &mut b.model.blocks {
        block.decl_order = draw.below(count) as u32;
    }
    for connector in &mut b.model.connectors {
        connector.decl_order = draw.below(7) as u32;
    }
    for _ in 0..b.model.connections.len() {
        let last = b.model.connections.len();
        b.model.connections.swap(draw.below(last), draw.below(last));
    }
    b
}

/// The first cycle a depth-first walk meets in `succ`, restricted to `residual`, taking roots and
/// each vertex's successors in `key` order: the walk BUILD made before the hubs, one explicit
/// sorted list per vertex and a cursor per frame.
fn pairwise_cycle<K: Ord>(
    succ: &[Vec<u32>],
    residual: &[bool],
    key: impl Fn(u32) -> K,
) -> Vec<u32> {
    let in_key_order = |vertices: &mut dyn Iterator<Item = u32>| -> Vec<u32> {
        let mut kept: Vec<u32> = vertices.filter(|&v| residual[v as usize]).collect();
        kept.sort_by_key(|&v| key(v));
        kept
    };
    let mut finished = vec![false; succ.len()];
    for root in in_key_order(&mut (0..succ.len() as u32)) {
        if finished[root as usize] {
            continue;
        }
        let mut stack = vec![(
            root,
            in_key_order(&mut succ[root as usize].iter().copied()),
            0,
        )];
        while let Some((u, successors, cursor)) = stack.last_mut() {
            let Some(&w) = successors.get(*cursor) else {
                finished[*u as usize] = true;
                stack.pop();
                continue;
            };
            *cursor += 1;
            if let Some(start) = stack.iter().position(|&(x, ..)| x == w) {
                return stack[start..].iter().map(|&(x, ..)| x).collect();
            }
            if !finished[w as usize] {
                let successors = in_key_order(&mut succ[w as usize].iter().copied());
                stack.push((w, successors, 0));
            }
        }
    }
    panic!("a residual graph has a cycle");
}

/// The two orders, or the refusal, from the pairs themselves.
fn pairwise_schedule(b: &ModelBuilder) -> Result<(Vec<BlockId>, Vec<ConnectorId>), BuildError> {
    let (model, blocks) = (&b.model, &b.blocks);
    let dag = pairwise_dag(model, blocks);
    let Some(connector_order) = reference_order(&dag, model) else {
        // What is left when no vertex is ready, by repeated scans.
        let mut residual = vec![true; dag.n];
        while let Some(v) = (0..dag.n).find(|&v| {
            residual[v]
                && !(0..dag.n).any(|u| residual[u] && dag.succ[u].contains(&ConnectorId(v as u32)))
        }) {
            residual[v] = false;
        }
        let succ: Vec<Vec<u32>> = dag
            .succ
            .iter()
            .map(|s| s.iter().map(|c| c.0).collect())
            .collect();
        let cycle = pairwise_cycle(&succ, &residual, |v| {
            let connector = &model.connectors[v as usize];
            let block = &model.blocks[connector.block.0 as usize];
            (block.decl_order, connector.decl_order, v)
        });
        let event_inputs = cycle
            .iter()
            .filter_map(|&v| {
                let block = model.connectors[v as usize].block.0 as usize;
                let port = model.blocks[block].inputs.iter().position(|&c| c.0 == v)?;
                let role = blocks[block].event_input_role(port)?;
                Some((connector_path(model, ConnectorId(v)), role))
            })
            .collect();
        return Err(BuildError::AlgebraicLoop {
            members: cycle
                .iter()
                .map(|&v| connector_path(model, ConnectorId(v)))
                .collect(),
            event_inputs,
        });
    };
    reference_block_order(model, blocks)
        .map(|order| (order, connector_order))
        .map_err(|(succ, residual)| BuildError::BlockAlgebraicLoop {
            members: pairwise_cycle(&succ, &residual, |v| {
                (model.blocks[v as usize].decl_order, v)
            })
            .into_iter()
            .map(|v| block_path(model, BlockId(v)))
            .collect(),
        })
}

/// What a draw reached, counted so that a change to it cannot quietly lose a case.
#[derive(Debug, Default)]
struct Reached {
    scheduled: usize,
    connector_loops: usize,
    block_loops: usize,
    /// Models one of whose blocks passes edges through a hub.
    hubs: usize,
    /// Connector loops with a member that is an output reading every input of a block of two or
    /// more outputs that do.
    loops_through_a_hub: usize,
    /// Connector loops with a member that has an event role.
    loops_with_an_event_input: usize,
}

/// Compare the schedule of `b` with the oracle's, in the form [`compile`] sorts and in the listed
/// one, and count what the model reached.
fn compare(case: usize, b: &ModelBuilder, reached: &mut Reached) {
    let expected = pairwise_schedule(b);
    let hub_dag = crate::build::build_hub_dag(&b.model, &b.blocks);
    let listed = build_feedthrough_dag(&b.model, &b.blocks);
    let pairs = pairwise_dag(&b.model, &b.blocks);
    assert_eq!(listed.succ, pairs.succ, "case {case}: the listed edges");
    assert_eq!(listed.indeg, pairs.indeg, "case {case}: the in-degrees");
    for (form, dag) in [("hub", &hub_dag), ("listed", &listed)] {
        let found = topo_sort(dag, &b.model, &b.blocks);
        match (&expected, &found) {
            (Ok((order, connector_order)), Ok(schedule)) => {
                assert_eq!(&schedule.order, order, "case {case}, {form}: block order");
                assert_eq!(
                    &schedule.connector_order, connector_order,
                    "case {case}, {form}: connector order"
                );
            }
            (Err(expected), Err(found)) => {
                assert_eq!(
                    format!("{found:?}"),
                    format!("{expected:?}"),
                    "case {case}, {form}: the refusal"
                );
                assert_eq!(
                    found.to_string(),
                    expected.to_string(),
                    "case {case}, {form}"
                );
            }
            (expected, found) => {
                panic!("case {case}, {form}: expected {expected:?}, found {found:?}")
            }
        }
    }
    reached.hubs += usize::from(hub_dag.succ.len() > hub_dag.n);
    match expected {
        Ok(_) => reached.scheduled += 1,
        Err(BuildError::BlockAlgebraicLoop { .. }) => reached.block_loops += 1,
        Err(BuildError::AlgebraicLoop {
            members,
            event_inputs,
        }) => {
            reached.connector_loops += 1;
            reached.loops_with_an_event_input += usize::from(!event_inputs.is_empty());
            let shared: Vec<String> = hub_dag.succ[hub_dag.n..]
                .iter()
                .filter(|outputs| outputs.len() > 1)
                .flatten()
                .map(|&y| connector_path(&b.model, y).to_string())
                .collect();
            reached.loops_through_a_hub +=
                usize::from(members.iter().any(|m| shared.contains(&m.to_string())));
        }
        Err(other) => panic!("case {case}: unexpected refusal {other:?}"),
    }
}

#[test]
fn random_feedthrough_tables_are_scheduled_and_refused_as_pair_by_pair() {
    let mut draw = Draw(0x1222);
    let mut reached = Reached::default();
    for case in 0..4000 {
        let b = described_model(&mut draw);
        compare(case, &b, &mut reached);
        // `compile` is that schedule: no block here has a continuous state edge.
        match (compile(&b.model, &b.blocks), pairwise_schedule(&b)) {
            (Ok(schedule), Ok((order, connector_order))) => {
                assert_eq!(schedule.order, order);
                assert_eq!(schedule.connector_order, connector_order);
            }
            (Err(found), Err(expected)) => assert_eq!(found.to_string(), expected.to_string()),
            (found, expected) => panic!("case {case}: {found:?}, expected {expected:?}"),
        }
    }
    // Measured: 3,050 scheduled, 603 connector and 347 block loops, 3,799 models with a hub, 277
    // loops through one and 310 with an event input. The floors are about half.
    assert!(reached.scheduled >= 1500, "{reached:?}");
    assert!(reached.connector_loops >= 300, "{reached:?}");
    assert!(reached.block_loops >= 170, "{reached:?}");
    assert!(reached.hubs >= 1900, "{reached:?}");
    assert!(reached.loops_through_a_hub >= 135, "{reached:?}");
    assert!(reached.loops_with_an_event_input >= 150, "{reached:?}");
}

#[test]
fn random_models_of_registry_blocks_are_scheduled_and_refused_as_pair_by_pair() {
    let mut draw = Draw(0x1222_0002);
    let mut reached = Reached::default();
    for case in 0..3000 {
        compare(case, &random_model(&mut draw, true), &mut reached);
    }
    // Measured: 366 scheduled, 2,395 connector and 239 block loops, 2,328 models with a hub, 510
    // loops through one and 320 with an event input. The floors are about half.
    assert!(reached.scheduled >= 180, "{reached:?}");
    assert!(reached.connector_loops >= 1200, "{reached:?}");
    assert!(reached.block_loops >= 120, "{reached:?}");
    assert!(reached.hubs >= 1150, "{reached:?}");
    assert!(reached.loops_through_a_hub >= 250, "{reached:?}");
    assert!(reached.loops_with_an_event_input >= 160, "{reached:?}");
}
