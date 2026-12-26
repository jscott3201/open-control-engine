//! The continuous-loop search (issue #1208) against a naive oracle on random models: an explicit
//! adjacency list of the Real graph written from the note's three rules, and one reachability
//! search per state edge (`O(state edges × graph)`, fine at this size). The two must agree on
//! whether a loop exists and which block it is named by, and the reported cycle must be a real
//! cycle of the oracle's graph and a shortest one.
//!
//! The oracle asks [`Block::feeds_through`] of every `(input, output)` pair and never reads
//! [`Block::feedthrough_inputs`], so the second draw, which mixes in classes whose port count a
//! parameter sets, checks each form of description the search reads (a shared hub vertex for
//! `All`, `Strided` lists, single inputs) against the pairs themselves, on 3,000 models whose
//! loops pass through those blocks, leave them by later outputs and share components with other
//! loops; it counts each of those and holds a floor under every count.

use super::*;

use crate::build_driver_of;
use crate::continuous;

/// splitmix64: a fixed, seeded sequence, so every run draws the same models.
pub(super) struct Draw(pub(super) u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The fixed-port classes drawn from: two with a state edge, feedthrough classes, `CDL.Discrete`
/// classes with and without declared feedthrough, and Boolean crossings.
const FIXED: [(&str, &[(&str, f64)]); 9] = [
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

/// Classes whose port count a parameter sets, drawn at small widths: one for each form of
/// description the search reads.
const WIDE: [&str; 6] = [
    // `All`, one output.
    "CDL.Reals.MultiSum",
    // `All` for every output, Real `y` and Integer `yIdx`.
    "CDL.Reals.Sort",
    // One input per output, selectors repeated, now and then one past the last input (no input).
    "CDL.Routing.RealExtractSignal",
    // One input per output, by mask.
    "CDL.Routing.RealVectorFilter",
    // By column: `Strided` with step `nCol`.
    "CDL.Reals.MatrixMax",
    // `All`, one of whose inputs is the Integer `index`.
    "CDL.Routing.RealExtractor",
];

/// Parameters for the `WIDE` class `class` at a drawn width of one to three.
fn wide_params(class: &str, draw: &mut Draw) -> Vec<(String, Value)> {
    let int = |name: String, value: usize| (name, Value::Integer(i64::try_from(value).unwrap()));
    let nin = 1 + draw.below(3);
    match class {
        "CDL.Reals.MultiSum" | "CDL.Reals.Sort" | "CDL.Routing.RealExtractor" => {
            vec![int("nin".into(), nin)]
        }
        "CDL.Routing.RealExtractSignal" => {
            let nout = 1 + draw.below(3);
            let mut params = vec![int("nin".into(), nin), int("nout".into(), nout)];
            for k in 1..=nout {
                params.push(int(format!("extract_{k}"), 1 + draw.below(nin + 1)));
            }
            params
        }
        "CDL.Routing.RealVectorFilter" => {
            let mask: Vec<bool> = (0..nin).map(|_| draw.below(3) != 0).collect();
            let nout = mask.iter().filter(|&&keep| keep).count();
            let mut params = vec![int("nin".into(), nin), int("nout".into(), nout)];
            for (k, &keep) in mask.iter().enumerate() {
                params.push((format!("msk_{}", k + 1), Value::Boolean(keep)));
            }
            params
        }
        "CDL.Reals.MatrixMax" => vec![
            int("nRow".into(), nin),
            int("nCol".into(), 2 + draw.below(2)),
            ("rowMax".into(), Value::Boolean(false)),
        ],
        other => panic!("{other} is not in the wide palette"),
    }
}

/// Between 3 and 16 blocks, each input driven by a random output of its type or (one in five)
/// left undriven. With `wide`, a third of the blocks are drawn from [`WIDE`]; without it the
/// draw is the one this test has always made.
pub(super) fn random_model(draw: &mut Draw, wide: bool) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let blocks = 3 + draw.below(14);
    for _ in 0..blocks {
        if wide && draw.below(3) == 0 {
            let class = WIDE[draw.below(WIDE.len())];
            let params = wide_params(class, draw);
            let params: Vec<(&str, Value)> = params
                .iter()
                .map(|(n, v)| (n.as_str(), v.clone()))
                .collect();
            b.block_real(make(class, &params));
        } else {
            let (class, params) = FIXED[draw.below(FIXED.len())];
            let params: Vec<(&str, Value)> =
                params.iter().map(|&(n, v)| (n, Value::Real(v))).collect();
            b.block_real(make(class, &params));
        }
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

/// Compare the search with the oracle on model `case`, whose oracle graph is `succ`: the same
/// verdict, the same named block, and a reported cycle that is a real, simple and shortest cycle
/// of `succ` through the named block's state edge. Returns that cycle when there is a loop.
fn compare(case: usize, b: &ModelBuilder, succ: &[Vec<usize>]) -> Option<Vec<usize>> {
    // The oracle's answer: the state-edge block first in declaration order whose `y` reaches its
    // `u`, and the length of the shortest way back.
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
        if let Some(back) = distances(succ, y)[u]
            && expected.is_none_or(|(best, ..)| key < best)
        {
            expected = Some((key, u, y, back));
        }
    }
    let driver_of = build_driver_of(&b.model);
    let found = continuous::find(&b.model, &b.blocks, &driver_of, true);
    match (expected, found) {
        (None, None) => None,
        (Some(((_, block), u, y, back)), Some(found)) => {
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
            Some(cycle)
        }
        (expected, found) => panic!(
            "case {case}: oracle {:?}, search {:?}",
            expected.map(|e| e.0),
            found.map(|f| f.block)
        ),
    }
}

#[test]
fn the_search_agrees_with_a_naive_oracle_on_random_models() {
    let mut draw = Draw(0x1208);
    let (mut looped, mut clear) = (0, 0);
    for case in 0..600 {
        let b = random_model(&mut draw, false);
        let succ = oracle_graph(&b.model, &b.blocks);
        match compare(case, &b, &succ) {
            Some(_) => looped += 1,
            None => clear += 1,
        }
    }
    // The draw exercises both outcomes often.
    assert!(
        looped > 100 && clear > 100,
        "looped {looped}, clear {clear}"
    );
}

/// What the wide draw reached, counted so that a change to the draw cannot quietly lose it.
#[derive(Debug, Default)]
struct Coverage {
    looped: usize,
    clear: usize,
    /// Per [`WIDE`] class: the models holding it, the refused ones among them, and the reported
    /// cycles that pass through it (from one of its inputs to one of its outputs).
    per_class: [(usize, usize, usize); WIDE.len()],
    /// Reported cycles that leave some block by an output other than its first.
    later_output: usize,
    /// Refused models whose loop's component holds more connectors than the reported cycle.
    multi_loop: usize,
    /// Of those, the ones whose component holds an output of a block that answers `All`.
    multi_loop_through_hub: usize,
}

/// The classes of [`WIDE`] that answer `All`, whose inputs the search reaches through a hub.
const ALL_CLASSES: [&str; 3] = [
    "CDL.Reals.MultiSum",
    "CDL.Reals.Sort",
    "CDL.Routing.RealExtractor",
];

#[test]
fn the_search_agrees_with_a_naive_oracle_on_random_models_with_wide_blocks() {
    let mut draw = Draw(0x1208_0002);
    let mut seen = Coverage::default();
    for case in 0..3000 {
        let b = random_model(&mut draw, true);
        let succ = oracle_graph(&b.model, &b.blocks);
        let found = compare(case, &b, &succ);
        let class_of = |c: usize| {
            let block = b.model.connectors[c].block;
            b.model.blocks[block.0 as usize].class_iri.as_ref()
        };
        for (k, class) in WIDE.iter().enumerate() {
            if b.model
                .blocks
                .iter()
                .any(|i| i.class_iri.as_ref() == *class)
            {
                seen.per_class[k].0 += 1;
                seen.per_class[k].1 += usize::from(found.is_some());
            }
        }
        let Some(cycle) = found else {
            seen.clear += 1;
            continue;
        };
        seen.looped += 1;
        let mut through = [false; WIDE.len()];
        let mut later = false;
        for k in 0..cycle.len() {
            let (v, w) = (cycle[k], cycle[(k + 1) % cycle.len()]);
            let (from, to) = (&b.model.connectors[v], &b.model.connectors[w]);
            if from.dir == Dir::In && to.dir == Dir::Out && from.block == to.block {
                if let Some(position) = WIDE.iter().position(|c| *c == class_of(w)) {
                    through[position] = true;
                }
                let first = b.model.blocks[to.block.0 as usize].outputs[0];
                later |= first.0 as usize != w;
            }
        }
        for (k, &crossed) in through.iter().enumerate() {
            seen.per_class[k].2 += usize::from(crossed);
        }
        seen.later_output += usize::from(later);
        // The loop's component: every connector the state edge's `y` reaches that reaches `u`.
        let (u, y) = (cycle[0], cycle[1]);
        let mut pred = vec![Vec::new(); succ.len()];
        for (v, targets) in succ.iter().enumerate() {
            for &w in targets {
                pred[w].push(v);
            }
        }
        let (from_y, to_u) = (distances(&succ, y), distances(&pred, u));
        let component: Vec<usize> = (0..succ.len())
            .filter(|&v| from_y[v].is_some() && to_u[v].is_some())
            .collect();
        if component.len() > cycle.len() {
            seen.multi_loop += 1;
            let hub = component.iter().any(|&c| {
                b.model.connectors[c].dir == Dir::Out && ALL_CLASSES.contains(&class_of(c))
            });
            seen.multi_loop_through_hub += usize::from(hub);
        }
    }
    // Measured: 758 refused and 2,242 clear; each class in 1,152 to 1,255 models, 255 to 335 of
    // them refused, on 33 to 130 reported cycles; 157 cycles leave a block by a later output; 288
    // components hold more than their cycle, 183 of them an `All` output. The floors are half.
    assert!(
        seen.looped > 100 && seen.clear > 100,
        "looped {}, clear {}: {seen:?}",
        seen.looped,
        seen.clear
    );
    for (class, &(held, refused, crossed)) in WIDE.iter().zip(&seen.per_class) {
        assert!(
            held >= 500 && refused >= 120 && crossed >= 15,
            "{class}: in {held} models, {refused} refused, on {crossed} cycles"
        );
    }
    assert!(seen.later_output >= 75, "{seen:?}");
    assert!(seen.multi_loop_through_hub >= 90, "{seen:?}");
}
