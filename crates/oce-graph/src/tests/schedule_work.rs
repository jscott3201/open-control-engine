//! The schedule costs work linear in the model (issue #1222): counted, not timed.
//!
//! `work::QUERIES` counts the questions BUILD's schedule and the blob decoder's schedule check ask
//! of a block's feedthrough, and `work::STEPS` the edges and vertices they pass; both exist in test
//! builds only. The bound is [`PER_VERTEX`] of the two together for each connector, block and
//! connection. `work::BUDGET` makes the code panic the moment it passes that bound, so quadratic
//! work fails at once instead of running for hours or filling the memory.
//!
//! The models hold one wide block of every registry class whose port count a parameter sets, at
//! two sizes, the larger about four times the smaller. At the larger, `CDL.Routing.RealExtractSignal`
//! with `nin = nout = 50,000` has 2.5 × 10⁹ pairs of an input and an output, and the bound for its
//! model is 1.2 × 10⁶.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use oce_blocks::{FeedthroughInputs, ResolvedBlockSignature, catalog};

use super::continuous_loop_work::add;
use super::*;

use crate::blob::{BlobSource, encode};
use crate::build_driver_of;
use crate::work::{BUDGET, QUERIES, STEPS};

/// The queries and steps the schedule may spend for each connector, block and connection. An edge
/// is drawn and then followed once by each sort that holds it; a refusal sorts and passes what is
/// left once more. Measured: at most 4.0 on the models that load and 7.0 on those refused.
const PER_VERTEX: usize = 8;

fn size(b: &ModelBuilder) -> usize {
    b.model.connectors.len() + b.model.blocks.len() + b.model.connections.len()
}

/// Run `body` with the counters at zero and the budget at `budget`: its result, the queries and
/// the steps.
fn measured<T>(budget: usize, body: impl FnOnce() -> T) -> (T, usize, usize) {
    QUERIES.set(0);
    STEPS.set(0);
    BUDGET.set(budget);
    let result = body();
    BUDGET.set(usize::MAX);
    (result, QUERIES.get(), STEPS.get())
}

/// The feedthrough questions [`Asked`] blocks have answered, over every thread.
#[derive(Default)]
struct Answers(AtomicUsize);

/// A block that counts the feedthrough questions it is asked and passes them on.
struct Asked {
    inner: Box<dyn Block>,
    answers: Arc<Answers>,
}

impl Block for Asked {
    fn signature(&self) -> &'static BlockSignature {
        self.inner.signature()
    }
    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        self.inner.resolved_signature()
    }
    fn kind(&self) -> BlockKind {
        self.inner.kind()
    }
    fn feeds_through(&self, in_idx: usize, out_idx: usize) -> bool {
        self.answers.0.fetch_add(1, Ordering::Relaxed);
        self.inner.feeds_through(in_idx, out_idx)
    }
    fn feedthrough_inputs(&self, out_idx: usize) -> FeedthroughInputs {
        self.answers.0.fetch_add(1, Ordering::Relaxed);
        // A `Scan` is answered by the wrapped block, whose own pairs are asked of `self`.
        self.inner.feedthrough_inputs(out_idx)
    }
}

/// Every width-driven class of the catalog with parameters for about `ports` ports.
fn wide_classes(ports: usize) -> Vec<(&'static str, Vec<(String, Value)>)> {
    let int = |name: &str, value: usize| {
        (
            name.to_owned(),
            Value::Integer(i64::try_from(value).unwrap()),
        )
    };
    let half = ports / 2;
    // A matrix gain names every cell of its matrix, so `side` × `side` of them for 2 × `side` ports.
    let side = half.isqrt();
    catalog()
        .iter()
        .filter(|entry| entry.width_driven)
        .map(|entry| {
            let suffix = entry.class_path.rsplit('.').next().unwrap();
            let params = match suffix {
                "Sort" => vec![int("nin", ports / 3)],
                "MatrixMax" | "MatrixMin" => vec![int("nRow", half / 200), int("nCol", 200)],
                "MatrixGain" => (1..=side)
                    .flat_map(|row| (1..=side).map(move |col| format!("K_{row}_{col}")))
                    .map(|cell| (cell, Value::Real(1.0)))
                    .collect(),
                s if s.ends_with("VectorReplicator") => {
                    vec![int("nin", 200), int("nout", ports / 200)]
                }
                s if s.ends_with("ScalarReplicator") => vec![int("nout", half)],
                s if s.ends_with("ExtractSignal") || s.ends_with("VectorFilter") => {
                    vec![int("nin", half), int("nout", half)]
                }
                _ => vec![int("nin", half)],
            };
            (entry.class_path, params)
        })
        .collect()
}

/// How the wide block is wired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wiring {
    /// Every input on a constant. The model loads.
    Clear,
    /// Every input on the output of a small algebraic loop declared after the block, so nothing of
    /// the block is ever ready and the search for the cycle walks all of it before it finds one.
    Behind,
    /// Each output into the next input of its type, so an output that reads one input makes a
    /// cycle through every port of the block.
    Through,
}

/// A model of one wide block, and which block it is.
fn wide(class: &str, params: &[(String, Value)], wiring: Wiring) -> (ModelBuilder, usize) {
    let params: Vec<(&str, Value)> = params
        .iter()
        .map(|(n, v)| (n.as_str(), v.clone()))
        .collect();
    let mut b = ModelBuilder::default();
    let mut constants = Vec::new();
    for (class, k) in [
        ("CDL.Reals.Sources.Constant", Value::Real(0.0)),
        ("CDL.Integers.Sources.Constant", Value::Integer(1)),
        ("CDL.Logical.Sources.Constant", Value::Boolean(false)),
    ] {
        constants.push(add(&mut b, class, &[("k", k)]).2[0]);
    }
    let (id, inputs, outputs) = add(&mut b, class, &params);
    let kind = |b: &ModelBuilder, c: ConnectorId| b.model.connectors[c.0 as usize].value_type;
    let of_kind = |b: &ModelBuilder, set: &[ConnectorId], wanted: ValueType| -> Vec<ConnectorId> {
        set.iter()
            .copied()
            .filter(|&c| kind(b, c) == wanted)
            .collect()
    };
    for (constant, (gate, value_type)) in constants.into_iter().zip([
        ("CDL.Reals.Add", ValueType::Real),
        ("CDL.Integers.Add", ValueType::Integer),
        ("CDL.Logical.And", ValueType::Boolean),
    ]) {
        let targets = of_kind(&b, &inputs, value_type);
        let mut driver = constant;
        if wiring == Wiring::Behind {
            let (_, gate_in, gate_out) = add(&mut b, gate, &[]);
            b.connect(gate_out[0], gate_in[0]);
            b.connect(constant, gate_in[1]);
            driver = gate_out[0];
        }
        let own = of_kind(&b, &outputs, value_type);
        for (k, &input) in targets.iter().enumerate() {
            // The outputs shifted by one: output `k` drives input `k + 1`, and the last closes.
            let previous = (k + targets.len() - 1) % targets.len();
            match own.get(previous) {
                Some(&output) if wiring == Wiring::Through => b.connect(output, input),
                _ => b.connect(driver, input),
            }
        }
    }
    (b, id.0 as usize)
}

/// Pairs of an input and an output of the wide block: what a pairwise construction asks.
fn pairs(b: &ModelBuilder, wide: usize) -> usize {
    b.model.blocks[wide].inputs.len() * b.model.blocks[wide].outputs.len()
}

/// About this many ports: the smaller and the larger size of each class.
const PORTS: [usize; 2] = [25_000, 100_000];

#[test]
fn every_wide_class_is_scheduled_in_linear_work() {
    let mut decisive = BTreeSet::new();
    for wiring in [Wiring::Clear, Wiring::Behind, Wiring::Through] {
        for (small, large) in wide_classes(PORTS[0])
            .into_iter()
            .zip(wide_classes(PORTS[1]))
        {
            let class = small.0;
            let mut counts = Vec::new();
            for (class, params) in [small, large] {
                let (mut b, wide_block) = wide(class, &params, wiring);
                let answers = Arc::new(Answers::default());
                for block in &mut b.blocks {
                    let inner = std::mem::replace(block, Box::new(WarningSource));
                    *block = Box::new(Asked {
                        inner,
                        answers: Arc::clone(&answers),
                    });
                }
                let budget = PER_VERTEX * size(&b);
                // The continuous-loop search and the event plan, which `compile` runs too, have
                // bounds of their own and do not count here.
                let (schedule, queries, steps) = measured(budget, || compile(&b.model, &b.blocks));
                match wiring {
                    Wiring::Clear => assert!(schedule.is_ok(), "{class}: {schedule:?}"),
                    Wiring::Behind => assert!(schedule.is_err(), "{class} behind a loop"),
                    Wiring::Through => {}
                }
                assert!(
                    queries + steps <= budget,
                    "{class}, {wiring:?}: {queries} queries and {steps} steps, bound {budget}"
                );
                // The blocks themselves were asked no more than the code counted.
                assert_eq!(
                    answers.0.load(Ordering::Relaxed),
                    queries,
                    "{class}, {wiring:?}"
                );
                if pairs(&b, wide_block) >= 10 * budget {
                    decisive.insert(class);
                }
                counts.push((queries as f64, steps as f64, size(&b) as f64));
            }
            // Four times the model, four times the work: quadratic work would take sixteen.
            let grown = counts[1].2 / counts[0].2;
            for (name, small, large) in [
                ("queries", counts[0].0, counts[1].0),
                ("steps", counts[0].1, counts[1].1),
            ] {
                assert!(
                    large / small <= 1.1 * grown,
                    "{class}, {wiring:?}: {name} grew {:.2} times for a model {grown:.2} times \
                     as large",
                    large / small
                );
            }
        }
    }
    // The classes a pairwise construction would have passed its budget on before a tenth of the
    // way: the three routing families in each value type, both matrix reductions and the sort.
    assert_eq!(decisive.len(), 12, "{decisive:?}");
}

/// `b` as a blob, its blocks in declaration order.
fn blob(b: &ModelBuilder) -> Vec<u8> {
    let schedule = Schedule {
        order: (0..b.model.blocks.len() as u32).map(BlockId).collect(),
        connector_order: Vec::new(),
        driver_of: build_driver_of(&b.model),
        events: crate::EventPlan::default(),
    };
    encode(&BlobSource {
        model: &b.model,
        blocks: &b.blocks,
        schedule: &schedule,
        content_id: None,
        inputs: &[],
        outputs: &[],
        frame_period: None,
    })
    .unwrap()
}

#[test]
fn the_decoders_schedule_check_is_linear_on_every_wide_class() {
    for (small, large) in wide_classes(PORTS[0])
        .into_iter()
        .zip(wide_classes(PORTS[1]))
    {
        for (class, params) in [small, large] {
            let (mut b, wide_block) = wide(class, &params, Wiring::Clear);
            // A stateful block that reads an output of the wide one when it fires, so that the
            // check has a block to ask.
            let output = b.model.blocks[wide_block].outputs[0];
            let reader = match b.model.connectors[output.0 as usize].value_type {
                ValueType::Real => "CDL.Reals.LimitSlewRate",
                ValueType::Integer => "CDL.Integers.Change",
                _ => "CDL.Logical.Edge",
            };
            let (_, reader_in, _) = add(&mut b, reader, &[]);
            b.connect(output, reader_in[0]);
            let stateful = b.blocks.last().unwrap();
            assert_eq!(stateful.kind(), BlockKind::Stateful, "{reader}");
            let asked = stateful.resolved_signature().outputs.len();
            let bytes = blob(&b);
            let budget = PER_VERTEX * size(&b);
            let (decoded, queries, steps) = measured(budget, || crate::blob::decode(&bytes).err());
            assert_eq!(decoded, None, "{class}");
            // One step for each connection, and only the stateful reader is asked anything.
            assert_eq!(steps, b.model.connections.len(), "{class}");
            assert!((1..=asked).contains(&queries), "{class}: {queries} queries");
        }
    }
}

#[test]
fn the_edges_of_a_dense_block_are_held_once_per_port() {
    // `CDL.Reals.Sort` of `n` inputs: `2n²` edges listed, `3n` through its hub.
    for n in [1_000, 100_000_usize] {
        let params = [("nin".to_owned(), Value::Integer(i64::try_from(n).unwrap()))];
        let (b, sort) = wide("CDL.Reals.Sort", &params, Wiring::Clear);
        let dag = crate::build::build_hub_dag(&b.model, &b.blocks);
        assert_eq!(dag.n, b.model.connectors.len());
        assert_eq!(dag.succ.len(), dag.n + 1, "one hub");
        let edges: usize = dag.succ.iter().map(Vec::len).sum();
        assert_eq!(edges, b.model.connections.len() + 3 * n);
        let held: usize = dag.succ.iter().map(Vec::capacity).sum();
        assert!(held <= 8 * size(&b), "{held} entries reserved");
        if n == 1_000 {
            let listed = build_feedthrough_dag(&b.model, &b.blocks);
            assert_eq!(listed.succ.len(), listed.n, "no hub in the listed form");
            let edges: usize = listed.succ.iter().map(Vec::len).sum();
            assert_eq!(edges, b.model.connections.len() + pairs(&b, sort));
        }
    }
}
