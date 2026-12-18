//! The continuous-loop search (issue #1208) against a naive oracle on random models: an explicit
//! adjacency list of the Real graph written from the note's three rules, and one reachability
//! search per state edge (`O(state edges × graph)`, fine at this size). The two must agree on
//! whether a loop exists and which block it is named by, and the reported cycle must be a real
//! cycle of the oracle's graph and a shortest one.

use super::*;

use crate::build_driver_of;
use crate::continuous;

/// splitmix64: a fixed, seeded sequence, so every run draws the same models.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The classes drawn from: two with a state edge, feedthrough classes, `CDL.Discrete` classes
/// with and without declared feedthrough, and Boolean crossings.
const PALETTE: [(&str, &[(&str, f64)]); 9] = [
    ("CDL.Reals.IntegratorWithReset", &[]),
    ("CDL.Reals.MovingAverage", &[("delta", 30.0)]),
    ("CDL.Reals.MultiplyByParameter", &[("k", 2.0)]),
    ("CDL.Reals.Add", &[]),
    ("CDL.Reals.LimitSlewRate", &[]),
    ("CDL.Discrete.UnitDelay", &[("samplePeriod", 1.0)]),
    ("CDL.Discrete.ZeroOrderHold", &[("samplePeriod", 1.0)]),
    ("CDL.Reals.GreaterThreshold", &[("t", 0.5)]),
    ("CDL.Conversions.BooleanToReal", &[]),
];

fn random_model(draw: &mut Draw) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let blocks = 3 + draw.below(14);
    for _ in 0..blocks {
        let (class, params) = PALETTE[draw.below(PALETTE.len())];
        let params: Vec<(&str, Value)> = params.iter().map(|&(n, v)| (n, Value::Real(v))).collect();
        b.block_real(make(class, &params));
    }
    let outputs: Vec<ConnectorId> = b
        .model
        .connectors
        .iter()
        .filter(|c| c.dir == Dir::Out)
        .map(|c| c.id)
        .collect();
    let inputs: Vec<ConnectorId> = b
        .model
        .connectors
        .iter()
        .filter(|c| c.dir == Dir::In)
        .map(|c| c.id)
        .collect();
    for input in inputs {
        if draw.below(5) == 0 {
            continue; // left undriven: BUILD does not judge drivers
        }
        let kind = b.model.connectors[input.0 as usize].value_type;
        let candidates: Vec<ConnectorId> = outputs
            .iter()
            .copied()
            .filter(|&o| b.model.connectors[o.0 as usize].value_type == kind)
            .collect();
        if !candidates.is_empty() {
            let from = candidates[draw.below(candidates.len())];
            b.connect(from, input);
        }
    }
    b
}

const STATE_EDGE_CLASSES: [&str; 2] = ["CDL.Reals.IntegratorWithReset", "CDL.Reals.MovingAverage"];

/// The Real graph of §8 as explicit adjacency lists, from the rules as the note writes them.
fn oracle_graph(model: &Model, blocks: &[Box<dyn Block>]) -> Vec<Vec<usize>> {
    let real = |c: ConnectorId| model.connectors[c.0 as usize].value_type == ValueType::Real;
    let mut succ = vec![Vec::new(); model.connectors.len()];
    for connection in &model.connections {
        if real(connection.from) && real(connection.to) {
            succ[connection.from.0 as usize].push(connection.to.0 as usize);
        }
    }
    for (instance, block) in model.blocks.iter().zip(blocks) {
        let class = instance.class_iri.as_ref();
        for (i, &u) in instance.inputs.iter().enumerate() {
            for (j, &y) in instance.outputs.iter().enumerate() {
                let feedthrough = !class.starts_with("CDL.Discrete.") && block.feeds_through(i, j);
                let state = STATE_EDGE_CLASSES.contains(&class) && i == 0 && j == 0;
                if real(u) && real(y) && (feedthrough || state) {
                    succ[u.0 as usize].push(y.0 as usize);
                }
            }
        }
    }
    succ
}

/// Breadth-first distances from `from` in `succ`.
fn distances(succ: &[Vec<usize>], from: usize) -> Vec<Option<usize>> {
    let mut distance = vec![None; succ.len()];
    distance[from] = Some(0);
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some(v) = queue.pop_front() {
        for &w in &succ[v] {
            if distance[w].is_none() {
                distance[w] = Some(distance[v].unwrap() + 1);
                queue.push_back(w);
            }
        }
    }
    distance
}

#[test]
fn the_search_agrees_with_a_naive_oracle_on_random_models() {
    let mut draw = Draw(0x1208);
    let (mut looped, mut clear) = (0, 0);
    for case in 0..600 {
        let b = random_model(&mut draw);
        let succ = oracle_graph(&b.model, &b.blocks);
        // The oracle's answer: the state-edge block first in declaration order whose `y` reaches
        // its `u`, and the length of the shortest way back.
        let mut expected: Option<((u32, u32), usize, usize, usize)> = None;
        for (index, instance) in b.model.blocks.iter().enumerate() {
            if !STATE_EDGE_CLASSES.contains(&instance.class_iri.as_ref()) {
                continue;
            }
            let (u, y) = (
                instance.inputs[0].0 as usize,
                instance.outputs[0].0 as usize,
            );
            let key = (instance.decl_order, index as u32);
            if let Some(back) = distances(&succ, y)[u]
                && expected.is_none_or(|(best, ..)| key < best)
            {
                expected = Some((key, u, y, back));
            }
        }
        let driver_of = build_driver_of(&b.model);
        let found = continuous::find(&b.model, &b.blocks, &driver_of, true);
        match (expected, found) {
            (None, None) => clear += 1,
            (Some(((_, block), u, y, back)), Some(found)) => {
                looped += 1;
                assert_eq!(found.block.0, block, "case {case}: named block");
                let cycle: Vec<usize> = found.cycle.iter().map(|c| c.0 as usize).collect();
                assert_eq!(
                    (cycle[0], cycle[1]),
                    (u, y),
                    "case {case}: starts at the state edge"
                );
                assert_eq!(cycle.len(), back + 1, "case {case}: a shortest cycle");
                for k in 0..cycle.len() {
                    let (v, w) = (cycle[k], cycle[(k + 1) % cycle.len()]);
                    assert!(
                        succ[v].contains(&w),
                        "case {case}: {v} -> {w} is not an edge"
                    );
                }
                let mut distinct = cycle.clone();
                distinct.sort_unstable();
                distinct.dedup();
                assert_eq!(distinct.len(), cycle.len(), "case {case}: a simple cycle");
                // The detection-only call, the decoder's, names the same block.
                let quick = continuous::find(&b.model, &b.blocks, &driver_of, false).unwrap();
                assert_eq!(quick.block, found.block);
                assert!(quick.cycle.is_empty());
            }
            (expected, found) => panic!(
                "case {case}: oracle {:?}, search {:?}",
                expected.map(|e| e.0),
                found.map(|f| f.block)
            ),
        }
    }
    // The draw exercises both outcomes often.
    assert!(
        looped > 100 && clear > 100,
        "looped {looped}, clear {clear}"
    );
}
