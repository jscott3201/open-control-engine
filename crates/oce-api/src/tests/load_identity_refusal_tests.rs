//! A load refuses a model it cannot name or continue (issue #817, owner ruling of 2026-11-28): a
//! model with no canonical content id is refused with the [`ContentIdError`] `content_id` would
//! return, and one no durable snapshot can be taken of with the [`EngineStateError`]
//! `state_snapshot` would return. Both refusals are in the shared build tail, so every load path
//! has them. No public load path builds a hand-built graph, and no tracked CXF document reaches
//! either refusal, so these models are hand-built.
//!
//! Each case starts from an engine holding a loaded model, and the refused load leaves that model,
//! its content id, its topology and its snapshot bytes as they were.

use std::cell::Cell;
use std::sync::Arc;

use oce_blocks::{
    Block, BlockKind, BlockSignature, Ctx, EventInputRole, EventSignal, ResolvedBlockSignature,
    Time,
};
use oce_graph::BuildError;
use oce_model::{
    Attrs, BlockId, BlockInstance, BoundaryOutput, Connector, ConnectorId, Dir, EnumClassId,
    ModelGraph, ParamTable, Value, ValueType,
};

use crate::diagnostics::{DiagnosticCapture, DiagnosticStage, OperationFailure};
use crate::engine::test_constructor;
use crate::tests::common::{build_accumulator_model, build_algebraic_loop_model, identified, rp};
use crate::tests::state_family_tests;
use crate::{ContentIdError, Engine, EngineStateError, OcError};

thread_local! {
    /// The blocks instantiated on this thread since the counter was last reset.
    static CONSTRUCTED: Cell<usize> = const { Cell::new(0) };
}

/// The registry's block, counted.
fn count(_: &BlockInstance, block: Box<dyn Block>) -> Box<dyn Block> {
    CONSTRUCTED.set(CONSTRUCTED.get() + 1);
    block
}

/// A registry block that reports no registered state contract (revision 0) and is otherwise the
/// registry's own. No registry class is stateful without a contract (`oce-blocks` holds each one
/// to revision 1), so only this test-only wrapper reaches that snapshot refusal.
struct NoStateContract {
    inner: Box<dyn Block>,
}

impl Block for NoStateContract {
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
        self.inner.feeds_through(in_idx, out_idx)
    }
    fn event_input_role(&self, in_idx: usize) -> Option<EventInputRole> {
        self.inner.event_input_role(in_idx)
    }
    fn settled_event_inputs(&self) -> &[usize] {
        self.inner.settled_event_inputs()
    }
    fn event_signal(&self) -> EventSignal {
        self.inner.event_signal()
    }
    fn state_len(&self) -> usize {
        self.inner.state_len()
    }
    fn constructed_words(&self) -> usize {
        self.inner.constructed_words()
    }
    fn init_state(&self, region: &mut [u64], params: &ParamTable) {
        self.inner.init_state(region, params);
    }
    fn state_contract_revision(&self) -> u32 {
        0
    }
    fn validate_state(&self, region: &[u64], state_t: Time, prev_t: Time) -> Result<(), String> {
        self.inner.validate_state(region, state_t, prev_t)
    }
    fn time_is_representable(&self, t_now: Time, region: &[u64]) -> bool {
        self.inner.time_is_representable(t_now, region)
    }
    fn simulation_time_is_representable(&self, first: Time, last: Time, region: &[u64]) -> bool {
        self.inner
            .simulation_time_is_representable(first, last, region)
    }
    fn step_algebraic(&self, ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        self.inner.step_algebraic(ctx, inputs, emit);
    }
    fn advance_state(&self, ctx: &Ctx<'_>, region: &mut [u64]) {
        self.inner.advance_state(ctx, region);
    }
    fn emit_from_state(
        &self,
        ctx: &Ctx<'_>,
        inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        self.inner.emit_from_state(ctx, inputs, region, emit);
    }
    fn update_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        self.inner.update_state(ctx, inputs, region);
    }
    fn commit_state(&self, ctx: &Ctx<'_>, inputs: &[Value], region: &mut [u64]) {
        self.inner.commit_state(ctx, inputs, region);
    }
}

/// [`count`], with every `CDL.Discrete.UnitDelay` wrapped in [`NoStateContract`].
fn count_without_delay_contracts(
    instance: &BlockInstance,
    block: Box<dyn Block>,
) -> Box<dyn Block> {
    let block = count(instance, block);
    if &*instance.class_iri == "CDL.Discrete.UnitDelay" {
        Box::new(NoStateContract { inner: block })
    } else {
        block
    }
}

/// An engine holding the named accumulator graph, and what a refused load must leave as it is.
fn loaded() -> (Engine, String) {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(build_accumulator_model().0, None)
        .expect("the named accumulator loads");
    let image = image(&engine);
    (engine, image)
}

/// The loaded model's content id, topology and durable snapshot bytes.
fn image(engine: &Engine) -> String {
    format!(
        "{} {:?} {:?}",
        engine.content_id().expect("a content id"),
        engine.topology(),
        engine.state_snapshot().expect("a snapshot").as_bytes()
    )
}

/// A Real connector owned by `block` and listed in none of its ports: no block reads or writes
/// it.
fn detached(model: &mut ModelGraph, block: u32, dir: Dir, iri: &str) -> ConnectorId {
    let id = ConnectorId(u32::try_from(model.connectors.len()).unwrap());
    model.connectors.push(
        Connector::new(id, BlockId(block), dir, ValueType::Real, id.0)
            .with_iri(iri)
            .with_attrs(Attrs::default_for(ValueType::Real))
            .unwrap(),
    );
    id
}

/// What a refused load reported.
struct Refusal {
    error: OcError,
    /// The stage its receipt records.
    stage: DiagnosticStage,
    /// The blocks instantiated before it.
    constructed: usize,
}

/// Load `model` through the shared build tail behind every load path, entered as the hand-built
/// and the CXF paths enter it (at stage `Validation`, the structural gate passed), into an engine
/// holding a loaded model, which must keep it. Each block is constructed through `construct`.
fn refuse_with(model: ModelGraph, construct: test_constructor::Wrap) -> Refusal {
    let (mut engine, before) = loaded();
    let _counted = test_constructor::install(construct);
    CONSTRUCTED.set(0);
    let mut capture = DiagnosticCapture::new(true, DiagnosticStage::Validation);
    let error = engine
        .build_validated_model_in_memory(model, None, Vec::new(), &mut capture)
        .map(drop)
        .expect_err("the load is refused");
    let constructed = CONSTRUCTED.get();
    let failure = OperationFailure::new(error, capture);
    assert!(engine.loaded);
    assert_eq!(
        image(&engine),
        before,
        "the refused load changed the engine"
    );
    Refusal {
        stage: failure.stage(),
        error: failure.into_error(),
        constructed,
    }
}

/// [`refuse_with`] the registry's blocks, counted.
fn refuse(model: ModelGraph) -> Refusal {
    refuse_with(model, count)
}

#[test]
fn instantiation_itself_reports_the_unregistered_class() {
    let mut model = build_accumulator_model().0;
    model.blocks[0].class_iri = Arc::from("CDL.Not.A.Class");
    assert!(matches!(
        crate::engine::instantiate_blocks(&model, None),
        Err(OcError::Load { detail }) if detail == "unknown block class: CDL.Not.A.Class"
    ));
}

#[test]
fn a_model_with_no_content_id_is_refused_with_the_content_id_error_before_any_block_is_built() {
    let unnamed_block = {
        let mut model = build_accumulator_model().0;
        model.blocks[2].instance_iri = None;
        model
    };
    let unregistered_class = {
        let mut model = build_accumulator_model().0;
        model.blocks[4].class_iri = Arc::from("CDL.Reals.NotARealBlock");
        model
    };
    let unknown_enumeration = {
        let mut model = build_accumulator_model().0;
        model.blocks[1].params.values.push((
            Arc::from("mode"),
            Value::Enum {
                class: EnumClassId(u32::MAX),
                ordinal: 1,
            },
        ));
        model
    };
    // A wire whose target is not in its owner's input ports.
    let unlisted_wire_target = {
        let mut model = build_accumulator_model().0;
        let target = model.connections[0].to;
        let owner = model.connectors[target.0 as usize].block.0 as usize;
        model.blocks[owner].inputs.retain(|port| *port != target);
        model
    };
    // A boundary input that drives no block's port.
    let detached_boundary_input = {
        let mut model = build_accumulator_model().0;
        let input = detached(&mut model, 0, Dir::In, "urn:probe:u");
        model.external_inputs.push(input);
        model
    };
    // A boundary output that no block's output port drives.
    let detached_boundary_output = {
        let mut model = build_accumulator_model().0;
        let source = detached(&mut model, 0, Dir::Out, "urn:probe:driver");
        model.boundary_outputs.push(BoundaryOutput {
            iri: Arc::from("urn:probe:y"),
            source,
            attrs: Attrs::default_for(ValueType::Real),
        });
        model
    };
    let cases: [(&str, ModelGraph, ContentIdError); 6] = [
        (
            "unnamed block",
            unnamed_block,
            ContentIdError::UnnamedBlock { block: 2 },
        ),
        (
            "unregistered class",
            unregistered_class,
            ContentIdError::UnregisteredClass {
                class_path: "CDL.Reals.NotARealBlock".to_owned(),
            },
        ),
        (
            "enumeration with no descriptor",
            unknown_enumeration,
            ContentIdError::UnknownEnumClass,
        ),
        (
            "wire target outside its owner's ports",
            unlisted_wire_target,
            ContentIdError::MalformedModel,
        ),
        (
            "detached boundary input",
            detached_boundary_input,
            ContentIdError::MalformedModel,
        ),
        (
            "detached boundary output",
            detached_boundary_output,
            ContentIdError::MalformedModel,
        ),
    ];
    for (case, model, expected) in cases {
        let refusal = refuse(model);
        assert!(
            matches!(&refusal.error, OcError::ContentId { source: error } if *error == expected),
            "{case}: {:?}",
            refusal.error
        );
        // The stage the load is in when the canonical encoding is checked, before instantiation.
        assert_eq!(refusal.stage, DiagnosticStage::Validation, "{case}");
        assert_eq!(refusal.constructed, 0, "{case}: no block is built first");
    }
}

#[test]
fn a_model_with_no_durable_snapshot_is_refused_with_the_state_error_as_the_last_refusal() {
    // Each has a content id: none of these identities enters it.
    let unnamed_connector = {
        let mut model = build_accumulator_model().0;
        model.connectors[3].iri = None;
        model
    };
    let shared_block_identity = {
        let mut model = build_accumulator_model().0;
        model.blocks[3].instance_iri = model.blocks[0].instance_iri.clone();
        model
    };
    let unlisted_connector = {
        let mut model = build_accumulator_model().0;
        detached(&mut model, 0, Dir::Out, "urn:probe:spare");
        model
    };
    // A type no snapshot carries. No registry class has such a port, and the builder refuses one
    // that is wired, so a boundary input stands in for it.
    let string_connector = {
        let parameters = ParamTable {
            values: vec![rp("samplePeriod", 1.0)],
        };
        let mut model = state_family_tests::model("CDL.Discrete.UnitDelay", parameters);
        let input = model.external_inputs[0];
        let connector = &mut model.connectors[input.0 as usize];
        connector.value_type = ValueType::String;
        connector.attrs = Attrs::default_for(connector.value_type);
        model
    };
    // Every identity named, but the delay reports no registered state contract. No registry
    // class does, so no real load reaches this cause; the wrapper stands in for one that would.
    let uncontracted_delay = build_accumulator_model().0;
    let cases: [(&str, ModelGraph, test_constructor::Wrap, &str); 5] = [
        (
            "unnamed connector",
            unnamed_connector,
            count,
            "durable connector has no authored host-visible path",
        ),
        (
            "two blocks under one IRI",
            shared_block_identity,
            count,
            "block key is not unique",
        ),
        (
            "connector outside its owner's ports",
            unlisted_connector,
            count,
            "connector is absent from its owner's ordered ports",
        ),
        (
            "String connector",
            string_connector,
            count,
            "connector is a String, which no state snapshot carries",
        ),
        (
            "stateful block with no registered state contract",
            uncontracted_delay,
            count_without_delay_contracts,
            "stateful block has no registered state-contract revision",
        ),
    ];
    for (case, model, construct, expected) in cases {
        let blocks = model.blocks.len();
        let refusal = refuse_with(model, construct);
        assert!(
            matches!(
                &refusal.error,
                OcError::State { source: EngineStateError::IneligibleModel { detail, .. } }
                    if detail == expected
            ),
            "{case}: {:?}",
            refusal.error
        );
        // The last refusal before the commit, after every block is built.
        assert_eq!(refusal.stage, DiagnosticStage::Projection, "{case}");
        assert_eq!(refusal.constructed, blocks, "{case}");
    }
}

#[test]
fn a_hand_built_load_reports_the_validators_defect_before_the_missing_content_id() {
    let mut model = build_accumulator_model().0;
    model.blocks[0].instance_iri = None;
    // The Limiter's bounds inverted: a defect of the document's own, which the validator reports.
    model.blocks[5].params.values = vec![rp("uMin", 3.0), rp("uMax", 0.0)];
    let error = Engine::new()
        .build_model_in_memory(model, None)
        .map(drop)
        .expect_err("refused");
    assert!(matches!(error, OcError::Validate { .. }), "{error:?}");
}

#[test]
fn the_missing_content_id_is_reported_before_an_algebraic_loop_and_the_snapshot_after_it() {
    let mut unnamed = build_algebraic_loop_model();
    unnamed.blocks[1].instance_iri = None;
    let error = Engine::new()
        .build_model_in_memory(unnamed, None)
        .map(drop)
        .expect_err("refused");
    assert!(
        matches!(
            error,
            OcError::ContentId {
                source: ContentIdError::UnnamedBlock { block: 1 }
            }
        ),
        "{error:?}"
    );

    let mut unnamed_connector = build_algebraic_loop_model();
    unnamed_connector.connectors[2].iri = None;
    let error = Engine::new()
        .build_model_in_memory(unnamed_connector, None)
        .map(drop)
        .expect_err("refused");
    assert!(
        matches!(
            error,
            OcError::Build {
                source: BuildError::AlgebraicLoop { .. }
            }
        ),
        "{error:?}"
    );
}

#[test]
fn a_reserved_lowering_block_needs_no_name_of_its_own() {
    // A boundary input passed straight through to a boundary output, as a CXF load lowers it: the
    // pass-through block has no instance IRI and is named by its two connectors' paths.
    let mut model = ModelGraph::new();
    let block = BlockId(0);
    let input = ConnectorId(0);
    let output = ConnectorId(1);
    for (id, dir, iri) in [
        (input, Dir::In, "urn:probe:u"),
        (output, Dir::Out, "urn:probe:y"),
    ] {
        model.connectors.push(
            Connector::new(id, block, dir, ValueType::Real, id.0)
                .with_iri(iri)
                .with_attrs(Attrs::default_for(ValueType::Real))
                .unwrap(),
        );
    }
    model.blocks.push(BlockInstance {
        id: block,
        class_iri: Arc::from("urn:oce:lowering#PassThrough.Real"),
        inputs: vec![input],
        outputs: vec![output],
        params: ParamTable::default(),
        decl_order: 0,
        instance_iri: None,
    });
    model.external_inputs.push(input);
    model.boundary_outputs.push(BoundaryOutput {
        iri: Arc::from("urn:probe:y"),
        source: output,
        attrs: Attrs::default_for(ValueType::Real),
    });
    let identified = identified(model.clone());
    assert!(identified.blocks[0].instance_iri.is_none());
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(model, Some("urn:probe:model"))
        .expect("a pass-through needs no name");
    engine.content_id().expect("a content id");
    engine.state_snapshot().expect("a snapshot");
}
