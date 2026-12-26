//! The continuous-loop search costs work linear in the model (issue #1208): counted, not timed.
//!
//! `continuous::STEPS`, compiled into test builds only, counts every unit of work the search does:
//! each pass over a buffer, each vertex entered, completed or queued, each successor step, each
//! input a hub lists and each [`Block::feeds_through`] query a scan makes. The bound is
//! [`UNITS_PER_VERTEX`] units per connector and per block. `continuous::BUDGET` makes the search
//! panic the moment it passes that bound, so a search that is not linear fails at once instead of
//! running for hours.
//!
//! The wide blocks are the shapes a hostile blob could carry: every registry class with Real ports
//! whose port count a parameter sets, at hundreds of thousands of ports. Asking
//! [`Block::feeds_through`] of every `(input, output)` pair of `CDL.Routing.RealExtractSignal`
//! with `nin = nout = 200,000` is 4 × 10¹⁰ queries; the bound for the whole model is under 10⁷.
//! The same model is then encoded as a blob and read back by the decoder and the summary reader.

use super::*;

use crate::blob::{BlobInput, BlobSource, encode, inspect};
use crate::build_driver_of;
use crate::continuous::{self, BUDGET, STEPS};

/// The units of work the search may spend per connector and per block. Each vertex costs a few
/// units whatever the model (its buffer entries, entering, completing, queueing, and the last
/// step of each successor walk), plus one per edge it follows and per input a scan asks; every
/// class in these models describes its inputs or has at most three. Measured: between 12 and 16
/// on these models, BUILD's breadth-first search included.
const UNITS_PER_VERTEX: usize = 16;

fn bound(b: &ModelBuilder) -> usize {
    UNITS_PER_VERTEX * (b.model.connectors.len() + b.model.blocks.len())
}

/// Run the search with the counter reset and the budget armed at `budget`; returns what it found
/// and the units it took.
fn measured(
    b: &ModelBuilder,
    want_cycle: bool,
    budget: usize,
) -> (Option<continuous::ContinuousLoop>, usize) {
    let driver_of = build_driver_of(&b.model);
    STEPS.with(|steps| steps.set(0));
    BUDGET.with(|limit| limit.set(budget));
    let found = continuous::find(&b.model, &b.blocks, &driver_of, want_cycle);
    BUDGET.with(|limit| limit.set(usize::MAX));
    (found, STEPS.with(std::cell::Cell::get))
}

/// Pairs of an integrator and a gain, each gain feeding the next integrator: a chain of `pairs`
/// pairs fed from a constant, or a ring when `closed`.
fn integrators_and_gains(pairs: usize, closed: bool) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let (_, _, zero) = b.block_real(make(
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(0.0))],
    ));
    let (_, _, off) = b.block_real(make(
        "CDL.Logical.Sources.Constant",
        &[("k", Value::Boolean(false))],
    ));
    let mut ends = Vec::with_capacity(pairs);
    for _ in 0..pairs {
        let (_, int_in, int_out) = b.block_real(make("CDL.Reals.IntegratorWithReset", &[]));
        b.connect(zero[0], int_in[1]);
        b.connect(off[0], int_in[2]);
        let (_, gain_in, gain_out) = b.block_real(make(
            "CDL.Reals.MultiplyByParameter",
            &[("k", Value::Real(0.5))],
        ));
        b.connect(int_out[0], gain_in[0]);
        ends.push((int_in[0], gain_out[0]));
    }
    for k in 1..pairs {
        b.connect(ends[k - 1].1, ends[k].0);
    }
    if closed {
        b.connect(ends[pairs - 1].1, ends[0].0);
    } else {
        b.connect(zero[0], ends[0].0);
    }
    b
}

/// 25,000 pairs: 50,002 blocks, 150,004 connectors.
const PAIRS: usize = 25_000;

#[test]
fn a_fifty_thousand_block_chain_is_searched_in_linear_work() {
    let b = integrators_and_gains(PAIRS, false);
    assert_eq!(b.model.blocks.len(), 2 * PAIRS + 2);
    let (found, steps) = measured(&b, true, bound(&b));
    assert!(found.is_none(), "an open chain is no loop");
    assert!(steps <= bound(&b), "{steps} units, bound {}", bound(&b));
}

#[test]
fn a_fifty_thousand_block_ring_is_found_and_named_in_linear_work() {
    let b = integrators_and_gains(PAIRS, true);
    // Detection alone, as the blob decoder runs it, then with the cycle, as BUILD runs it.
    let (found, quick_steps) = measured(&b, false, bound(&b));
    assert!(found.is_some_and(|found| found.cycle.is_empty()));
    let (found, steps) = measured(&b, true, bound(&b));
    let found = found.expect("the ring is a continuous loop");
    assert_eq!(found.cycle.len(), 4 * PAIRS, "the whole ring");
    assert!(quick_steps < steps);
    assert!(steps <= bound(&b), "{steps} units, bound {}", bound(&b));
    // Through BUILD: the refusal names the first members and the ring's length.
    match compile(&b.model, &b.blocks) {
        Err(BuildError::ContinuousLoop {
            members, cycle_len, ..
        }) => {
            assert_eq!(cycle_len, 4 * PAIRS);
            assert_eq!(members.len(), crate::MAX_CONTINUOUS_LOOP_MEMBERS);
        }
        other => panic!("expected a continuous loop, got {other:?}"),
    }
}

#[test]
fn the_work_grows_in_proportion_to_the_ring() {
    // Four times the ring, four times the work: a quadratic search would take sixteen.
    let small = integrators_and_gains(PAIRS / 4, true);
    let (_, small_steps) = measured(&small, true, usize::MAX);
    let large = integrators_and_gains(PAIRS, true);
    let (_, large_steps) = measured(&large, true, usize::MAX);
    let ratio = large_steps as f64 / small_steps as f64;
    assert!((3.9..4.1).contains(&ratio), "units grew {ratio:.3}x");
}

/// Add `class` with `params`, recorded on the instance too so the model encodes as a blob.
pub(super) fn add(
    b: &mut ModelBuilder,
    class: &str,
    params: &[(&str, Value)],
) -> (BlockId, Vec<ConnectorId>, Vec<ConnectorId>) {
    let (id, inputs, outputs) = b.block_real(make(class, params));
    b.model.blocks[id.0 as usize].params = param_table(params);
    (id, inputs, outputs)
}

/// An integrator (block 2, after its two constants) and one wide block of `class`: every Real
/// input of the wide block is driven by the integrator's `y` when `looped`, and left for a
/// boundary input otherwise; its Integer inputs come from a constant; its output 0 drives the
/// integrator's `u`. So when `looped` the model's one continuous loop is `u`, `y`, a wide input,
/// the wide output 0.
fn wide(class: &str, params: &[(&str, Value)], looped: bool) -> (ModelBuilder, Vec<ConnectorId>) {
    let mut b = ModelBuilder::default();
    let (_, _, reset) = add(
        &mut b,
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(0.0))],
    );
    let (_, _, trigger) = add(
        &mut b,
        "CDL.Logical.Sources.Constant",
        &[("k", Value::Boolean(false))],
    );
    let (_, int_in, int_out) = add(&mut b, "CDL.Reals.IntegratorWithReset", &[]);
    b.connect(reset[0], int_in[1]);
    b.connect(trigger[0], int_in[2]);
    let (_, _, index) = add(
        &mut b,
        "CDL.Integers.Sources.Constant",
        &[("k", Value::Integer(1))],
    );
    let (_, inputs, outputs) = add(&mut b, class, params);
    let mut open = Vec::new();
    for &input in &inputs {
        match b.model.connectors[input.0 as usize].value_type {
            ValueType::Real if looped => b.connect(int_out[0], input),
            ValueType::Real => open.push(input),
            ValueType::Integer => b.connect(index[0], input),
            other => panic!("no driver for a {other:?} input"),
        }
    }
    b.connect(outputs[0], int_in[0]);
    (b, open)
}

/// Every registry class with Real inputs and outputs whose port count a parameter sets, wide; the
/// matrix reductions along both axes. (`CDL.Reals.Sources.TimeTable` has no input.)
fn wide_cases() -> Vec<(&'static str, Vec<(&'static str, Value)>)> {
    let int = Value::Integer;
    vec![
        (
            "CDL.Routing.RealExtractSignal",
            vec![("nin", int(200_000)), ("nout", int(200_000))],
        ),
        (
            "CDL.Routing.RealVectorFilter",
            vec![("nin", int(200_000)), ("nout", int(200_000))],
        ),
        (
            "CDL.Routing.RealVectorReplicator",
            vec![("nin", int(1_000)), ("nout", int(200))],
        ),
        (
            "CDL.Reals.MatrixMax",
            vec![
                ("nRow", int(1_000)),
                ("nCol", int(200)),
                ("rowMax", Value::Boolean(true)),
            ],
        ),
        (
            "CDL.Reals.MatrixMax",
            vec![
                ("nRow", int(200)),
                ("nCol", int(1_000)),
                ("rowMax", Value::Boolean(false)),
            ],
        ),
        (
            "CDL.Reals.MatrixMin",
            vec![
                ("nRow", int(1_000)),
                ("nCol", int(200)),
                ("rowMin", Value::Boolean(true)),
            ],
        ),
        (
            "CDL.Reals.MatrixMin",
            vec![
                ("nRow", int(200)),
                ("nCol", int(1_000)),
                ("rowMin", Value::Boolean(false)),
            ],
        ),
        ("CDL.Reals.Sort", vec![("nin", int(200_000))]),
        (
            "CDL.Reals.MatrixGain",
            vec![("K_1000_1000", Value::Real(1.0))],
        ),
        ("CDL.Reals.MultiSum", vec![("nin", int(200_000))]),
        ("CDL.Reals.MultiMax", vec![("nin", int(200_000))]),
        ("CDL.Reals.MultiMin", vec![("nin", int(200_000))]),
        ("CDL.Routing.RealExtractor", vec![("nin", int(200_000))]),
        (
            "CDL.Routing.RealScalarReplicator",
            vec![("nout", int(200_000))],
        ),
    ]
}

/// The `(Real input, Real output)` pairs of block `block`.
fn real_pairs(b: &ModelBuilder, block: usize) -> usize {
    let real = |c: &ConnectorId| b.model.connectors[c.0 as usize].value_type == ValueType::Real;
    let instance = &b.model.blocks[block];
    instance.inputs.iter().filter(|c| real(c)).count()
        * instance.outputs.iter().filter(|c| real(c)).count()
}

#[test]
fn every_wide_class_is_searched_in_linear_work_through_its_description() {
    for (class, params) in wide_cases() {
        for looped in [false, true] {
            let (b, _) = wide(class, &params, looped);
            let wide_block = b.model.blocks.len() - 1;
            let budget = bound(&b);
            let (found, steps) = measured(&b, true, budget);
            assert!(steps <= budget, "{class}: {steps} units, bound {budget}");
            if !looped {
                assert!(found.is_none(), "{class}: no loop without the feedback");
                continue;
            }
            let found = found.unwrap_or_else(|| panic!("{class}: the loop is found"));
            assert_eq!(found.block, BlockId(2), "{class}: named by its integrator");
            // The shortest way back: the integrator's `u` and `y`, the first Real input of the
            // wide block that output 0 reads, and output 0.
            let instance = &b.model.blocks[wide_block];
            let first = (0..instance.inputs.len())
                .find(|&p| {
                    b.model.connectors[instance.inputs[p].0 as usize].value_type == ValueType::Real
                        && b.blocks[wide_block].feeds_through(p, 0)
                })
                .unwrap();
            let integrator = &b.model.blocks[2];
            assert_eq!(
                found.cycle,
                [
                    integrator.inputs[0],
                    integrator.outputs[0],
                    instance.inputs[first],
                    instance.outputs[0],
                ],
                "{class}"
            );
        }
    }
}

#[test]
fn the_wide_cases_are_ones_a_pairwise_search_could_not_finish() {
    // The sparse and dense classes whose pairs outnumber the bound tenfold or more: a search that
    // asked every pair would pass its budget before it was a tenth done.
    let mut decisive = 0;
    for (class, params) in wide_cases() {
        let (b, _) = wide(class, &params, true);
        if real_pairs(&b, b.model.blocks.len() - 1) >= 10 * bound(&b) {
            decisive += 1;
        }
    }
    assert_eq!(
        decisive, 9,
        "ExtractSignal, VectorFilter, VectorReplicator, MatrixMax and MatrixMin on both axes, Sort, MatrixGain"
    );
}

#[test]
fn a_hub_is_listed_once_however_many_of_its_outputs_lie_on_the_loop() {
    // Every output of a dense `MatrixGain` (each answers `All`) feeds a `MultiSum` into the
    // integrator, and the integrator feeds every gain input: all 1,024 gain outputs lie in the
    // loop's component, and the naming search reaches each of them before it reaches `y`. Listing
    // the gain's inputs once per output, in the component search or in the naming of the cycle,
    // would read 2²⁰ inputs; the bound for the model is about 49,000 units.
    let side = 1024;
    let mut b = ModelBuilder::default();
    let (_, _, reset) = add(
        &mut b,
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(0.0))],
    );
    let (_, _, trigger) = add(
        &mut b,
        "CDL.Logical.Sources.Constant",
        &[("k", Value::Boolean(false))],
    );
    let (_, int_in, int_out) = add(&mut b, "CDL.Reals.IntegratorWithReset", &[]);
    b.connect(reset[0], int_in[1]);
    b.connect(trigger[0], int_in[2]);
    let gain = format!("K_{side}_{side}");
    let (_, gain_in, gain_out) = add(
        &mut b,
        "CDL.Reals.MatrixGain",
        &[(gain.as_str(), Value::Real(1.0))],
    );
    let (_, sum_in, sum_out) = add(
        &mut b,
        "CDL.Reals.MultiSum",
        &[("nin", Value::Integer(i64::try_from(side).unwrap()))],
    );
    assert_eq!(
        (gain_in.len(), gain_out.len(), sum_in.len()),
        (side, side, side)
    );
    for &input in &gain_in {
        b.connect(int_out[0], input);
    }
    for (&output, &input) in gain_out.iter().zip(&sum_in) {
        b.connect(output, input);
    }
    b.connect(sum_out[0], int_in[0]);
    assert!(side * side >= 20 * bound(&b), "bound {}", bound(&b));
    for want_cycle in [false, true] {
        let (found, steps) = measured(&b, want_cycle, bound(&b));
        assert!(steps <= bound(&b), "{steps} units, bound {}", bound(&b));
        let found = found.expect("a continuous loop");
        assert_eq!(found.block, BlockId(2));
        if want_cycle {
            assert_eq!(
                found.cycle,
                [
                    int_in[0],
                    int_out[0],
                    gain_in[0],
                    gain_out[0],
                    sum_in[0],
                    sum_out[0]
                ]
            );
        }
    }
}

/// The wide model as a blob: the integrator's reset inputs on constants, every open wide input on
/// one boundary input.
fn wide_blob(class: &str, params: &[(&str, Value)], looped: bool) -> (Vec<u8>, usize) {
    let (b, open) = wide(class, params, looped);
    let schedule = Schedule {
        order: (0..b.model.blocks.len())
            .map(|i| BlockId(u32::try_from(i).unwrap()))
            .collect(),
        connector_order: Vec::new(),
        driver_of: build_driver_of(&b.model),
        events: crate::EventPlan::default(),
    };
    let inputs: Vec<BlobInput<'_>> = if open.is_empty() {
        Vec::new()
    } else {
        vec![BlobInput {
            path: "urn:test:wide",
            value_type: ValueType::Real,
            min: None,
            max: None,
            semantic_point: &[],
            targets: open,
        }]
    };
    let bytes = encode(&BlobSource {
        model: &b.model,
        blocks: &b.blocks,
        schedule: &schedule,
        content_id: None,
        inputs: &inputs,
        outputs: &[],
        frame_period: None,
    })
    .unwrap();
    (bytes, bound(&b))
}

#[test]
fn a_hostile_wide_routing_blob_is_decoded_and_summarised_in_linear_work() {
    // The reviewer's shape: one `RealExtractSignal` of 200,000 inputs and outputs, every input on
    // one boundary input, beside one integrator that arms the check.
    let class = "CDL.Routing.RealExtractSignal";
    let params = [
        ("nin", Value::Integer(200_000)),
        ("nout", Value::Integer(200_000)),
    ];
    for looped in [false, true] {
        let (bytes, budget) = wide_blob(class, &params, looped);
        for reader in ["decode", "inspect"] {
            STEPS.with(|steps| steps.set(0));
            BUDGET.with(|limit| limit.set(budget));
            let refusal = match reader {
                "decode" => crate::blob::decode(&bytes).err(),
                _ => inspect(&bytes).unwrap().decode_refusal,
            };
            BUDGET.with(|limit| limit.set(usize::MAX));
            let steps = STEPS.with(std::cell::Cell::get);
            assert!(steps <= budget, "{reader}: {steps} units, bound {budget}");
            let expected = looped.then_some(crate::blob::BlobError::ContinuousLoop { block: 2 });
            assert_eq!(refusal, expected, "{reader}, looped {looped}");
        }
    }
}
