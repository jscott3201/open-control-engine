//! Shared helpers for facade tests. Builds a **hand-built** flattened model with **no parser** and
//! asserts the engine's load → BUILD → tick contract end to end:
//!
//! - the `Engine` loads a hand-built `ModelGraph` and ticks it;
//! - a multi-tick run advances the canonical `Add`/`UnitDelay` feedback accumulator with a
//!   true **one-tick** delay (1, 2, 3, 4 — not the two-tick delay an inline emit-then-update gives);
//! - an injected feedthrough cycle is rejected with a typed [`BuildError::AlgebraicLoop`];
//! - determinism: two independent compiles of the same model produce **byte-identical**
//!   `order`/`connector_order`/`driver_of`;
//! - the plain-data resolved-model projection a load returns.

pub(super) use std::sync::Arc;

pub(super) use oce_graph::BuildError;
pub(super) use oce_model::resolved_model::{DomainKey, ResolvedModel};
pub(super) use oce_model::{
    BlockId, BlockInstance, Connection, Connector, ConnectorId, Dir, ModelGraph, ParamTable, Value,
    ValueType,
};

pub(super) use crate::{Engine, OcError, PointDirection, RunMode};

/// Owned inspection image for lifecycle tests, not a public receipt or raw-output API.
pub(super) fn output_image(engine: &Engine) -> Vec<(String, Value)> {
    engine
        .io()
        .iter()
        .filter(|point| point.direction == PointDirection::Out)
        .map(|point| {
            let value = engine.get_output(&point.path).unwrap();
            (point.path, value)
        })
        .collect()
}

/// Build the record of the model `engine` holds now, after a test edited `engine.model` in place
/// past every admission check, and give it to the engine.
pub(super) fn record_edited_model(engine: &mut Engine) -> Result<(), crate::EngineStateError> {
    let source = engine.manifest_source();
    let any = crate::state_program::any_length;
    let program = crate::state_program::ProgramRecord::build(&source, &engine.model_id, any)?;
    engine.program = Some(Arc::new(program));
    Ok(())
}

/// Submit explicitly supplied complete observations through the sole execution boundary.
pub(super) fn advance(
    engine: &mut Engine,
    time: f64,
    entries: &[(&str, Value)],
) -> Result<crate::CompletedFrame, OcError> {
    let prepared = engine.prepare_frame(time, entries)?;
    engine.execute_frame(prepared)
}

/// Synthetic complete observations for inventory/snapshot tests, not numeric oracles or host policy.
/// Choose zero when in-domain, otherwise a declared bound. Never read prior connector values.
pub(crate) fn advance_synthetic(
    engine: &mut Engine,
    time: f64,
) -> Result<crate::CompletedFrame, OcError> {
    let inputs: Vec<_> = engine
        .input_definitions()?
        .into_iter()
        .map(|definition| {
            let zero = definition.value_type.zero_value();
            let value = if definition.accepts_domain(&zero) {
                zero
            } else {
                definition
                    .min
                    .or(definition.max)
                    .expect("bounded synthetic fixture input")
            };
            (definition.path, value)
        })
        .collect();
    let entries: Vec<_> = inputs
        .iter()
        .map(|(p, v)| (p.as_str(), v.clone()))
        .collect();
    advance(engine, time, &entries)
}

/// Tiny hand-builder for a flattened [`ModelGraph`]: dense block/connector ids are assigned in
/// declaration order (so `decl_order == id`), which is exactly what the deterministic scheduler
/// tie-breaks on. Keeps the exit-criteria graphs readable without a parser.
pub(crate) struct Mb {
    m: ModelGraph,
}

impl Mb {
    pub(crate) fn new() -> Self {
        Self {
            m: ModelGraph::new(),
        }
    }

    /// Append a block with `ins` input connectors and `outs` output connectors (typed), plus its
    /// ground params; returns `(block, input connector ids, output connector ids)`.
    pub(crate) fn block(
        &mut self,
        class: &str,
        ins: &[ValueType],
        outs: &[ValueType],
        params: Vec<(Arc<str>, Value)>,
    ) -> (BlockId, Vec<ConnectorId>, Vec<ConnectorId>) {
        let bid = BlockId(self.m.blocks.len() as u32);
        let push_conn = |m: &mut ModelGraph, dir: Dir, vt: ValueType| {
            let id = ConnectorId(m.connectors.len() as u32);
            m.connectors.push(Connector::new(id, bid, dir, vt, id.0));
            id
        };
        let in_ids: Vec<ConnectorId> = ins
            .iter()
            .map(|&vt| push_conn(&mut self.m, Dir::In, vt))
            .collect();
        let out_ids: Vec<ConnectorId> = outs
            .iter()
            .map(|&vt| push_conn(&mut self.m, Dir::Out, vt))
            .collect();
        self.m.blocks.push(BlockInstance {
            id: bid,
            class_iri: Arc::from(class),
            inputs: in_ids.clone(),
            outputs: out_ids.clone(),
            params: ParamTable { values: params },
            decl_order: bid.0,
            instance_iri: None,
        });
        (bid, in_ids, out_ids)
    }

    pub(crate) fn connect(&mut self, from: ConnectorId, to: ConnectorId) {
        self.m.connections.push(Connection { from, to });
    }

    /// The model, given the identities every load requires through [`identified`].
    pub(crate) fn finish(self) -> ModelGraph {
        identified(self.m)
    }
}

/// Give a hand-built model the identities a load requires of every model, and nothing else: each
/// non-reserved block with no instance IRI is named `b<id>`, and each connector with no IRI is
/// named `conn#<id>`.
///
/// A load refuses a model with no content id or no durable snapshot (issue #817, owner ruling of
/// 2026-11-28), and a hand-built model whose blocks or connectors are unnamed has neither. This is
/// the one helper a test that loads a hand-built model to test something else names it through;
/// the refusal itself is tested on models with names taken out again
/// (`load_identity_refusal_tests.rs`, `state_tests.rs`).
///
/// The names are the synthetic ones the facade already shows for an unnamed block or connector,
/// so these do not move: a block's parameter paths (`b<id>.<name>`) and topology name (`b<id>`),
/// and a connector's point, input and output path (`conn#<id>`). Two things do move for a model
/// named here, and no test pins them: the resolved model's block keys in `LoadedModel.model`
/// (`b<id>` where an unnamed block was `block#<id>`), and the model id synthesized from that
/// projection when the load names no model IRI. Reserved lowering blocks stay unnamed, as a CXF
/// load leaves them: a pass-through is keyed by its two connectors' paths. An IRI a test set itself
/// is kept.
pub(crate) fn identified(mut model: ModelGraph) -> ModelGraph {
    for block in &mut model.blocks {
        let reserved = oce_blocks::catalog()
            .iter()
            .any(|entry| entry.reserved && entry.class_path == &*block.class_iri);
        if block.instance_iri.is_none() && !reserved {
            block.instance_iri = Some(Arc::from(format!("b{}", block.id.0)));
        }
    }
    for connector in &mut model.connectors {
        if connector.iri.is_none() {
            connector.iri = Some(Arc::from(format!("conn#{}", connector.id.0)));
        }
    }
    model
}

pub(crate) fn rp(name: &str, v: f64) -> (Arc<str>, Value) {
    (Arc::from(name), Value::Real(v))
}

/// The canonical accumulator graph (6 blocks): a `Constant(1)` drives an `Add` that is closed into
/// a one-sample feedback loop by a `UnitDelay` (the accumulator `acc(k) = acc(k-1) + 1`), with a
/// `Constant(2.5)` + `Greater` comparator and a `Limiter[0,3]` reading the accumulator. Returns the
/// model plus the `(add_out, greater_out, limiter_out)` connectors to probe.
pub(crate) fn build_accumulator_model() -> (ModelGraph, ConnectorId, ConnectorId, ConnectorId) {
    let mut mb = Mb::new();
    let (_, _, c1) = mb.block(
        "CDL.Reals.Sources.Constant",
        &[],
        &[ValueType::Real],
        vec![rp("k", 1.0)],
    );
    let (_, add_in, add_out) = mb.block(
        "CDL.Reals.Add",
        &[ValueType::Real, ValueType::Real],
        &[ValueType::Real],
        vec![],
    );
    let (_, ud_in, ud_out) = mb.block(
        "CDL.Discrete.UnitDelay",
        &[ValueType::Real],
        &[ValueType::Real],
        vec![rp("samplePeriod", 1.0)],
    );
    let (_, _, c2) = mb.block(
        "CDL.Reals.Sources.Constant",
        &[],
        &[ValueType::Real],
        vec![rp("k", 2.5)],
    );
    let (_, gt_in, gt_out) = mb.block(
        "CDL.Reals.Greater",
        &[ValueType::Real, ValueType::Real],
        &[ValueType::Boolean],
        vec![],
    );
    let (_, lim_in, lim_out) = mb.block(
        "CDL.Reals.Limiter",
        &[ValueType::Real],
        &[ValueType::Real],
        vec![rp("uMin", 0.0), rp("uMax", 3.0)],
    );

    mb.connect(c1[0], add_in[0]); // Constant(1) → Add.u1
    mb.connect(ud_out[0], add_in[1]); // UnitDelay → Add.u2  (the feedback edge)
    mb.connect(add_out[0], ud_in[0]); // Add → UnitDelay      (closes the loop; UnitDelay cuts it)
    mb.connect(add_out[0], gt_in[0]); // Add → Greater.u1
    mb.connect(c2[0], gt_in[1]); // Constant(2.5) → Greater.u2
    mb.connect(add_out[0], lim_in[0]); // Add → Limiter

    (mb.finish(), add_out[0], gt_out[0], lim_out[0])
}

/// Two `Add` blocks driving each other: a feedthrough cycle with **no** state-holding loop-breaker
/// — the model an engine must reject (CDL §7.16), not silently solve.
pub(crate) fn build_algebraic_loop_model() -> ModelGraph {
    let mut mb = Mb::new();
    let (_, a_in, a_out) = mb.block(
        "CDL.Reals.Add",
        &[ValueType::Real, ValueType::Real],
        &[ValueType::Real],
        vec![],
    );
    let (_, b_in, b_out) = mb.block(
        "CDL.Reals.Add",
        &[ValueType::Real, ValueType::Real],
        &[ValueType::Real],
        vec![],
    );
    mb.connect(a_out[0], b_in[0]);
    mb.connect(b_out[0], a_in[0]);
    let mut model = mb.finish();
    model.external_inputs = vec![a_in[1], b_in[1]];
    model
}

/// `number` as a finding of the parameter check writes it: `1e-37`, `0.08`, `4`. It is what `{:?}`
/// writes, without the `.0` of a whole number.
pub(crate) fn shown(number: f64) -> String {
    let text = format!("{number:?}");
    text.strip_suffix(".0").unwrap_or(&text).to_owned()
}
