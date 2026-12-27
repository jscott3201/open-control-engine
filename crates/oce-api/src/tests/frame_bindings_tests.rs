//! Load-time input bindings and block identity on complete frames.

use super::common::*;

#[test]
fn an_unnamed_pass_through_keeps_its_place_before_a_warning_source() {
    use oce_model::{Attrs, BoundaryOutput};

    const SOURCE: &str = "urn:probe:alarm";
    let mut builder = Mb::new();
    let (_, pass_inputs, pass_outputs) = builder.block(
        "urn:oce:lowering#PassThrough.Boolean",
        &[ValueType::Boolean],
        &[ValueType::Boolean],
        vec![],
    );
    let (_, assert_inputs, _) = builder.block(
        "CDL.Utilities.Assert",
        &[ValueType::Boolean],
        &[],
        vec![(Arc::from("message"), Value::String(Arc::from("alarm")))],
    );
    let mut model = builder.finish();
    assert!(model.blocks[0].instance_iri.is_none());
    model.blocks[1].instance_iri = Some(Arc::from(SOURCE));
    model
        .external_inputs
        .extend([pass_inputs[0], assert_inputs[0]]);
    model.boundary_outputs.push(BoundaryOutput {
        iri: Arc::from("conn#1"),
        source: pass_outputs[0],
        attrs: Attrs::default_for(ValueType::Boolean),
    });

    let mut engine = Engine::new();
    engine.build_model_in_memory(model, None).unwrap();
    let slots = engine.frame_slots().unwrap();
    let named = advance(
        &mut engine,
        0.0,
        &[
            ("conn#0", Value::Boolean(false)),
            ("conn#2", Value::Boolean(false)),
        ],
    )
    .unwrap();
    let slot = engine
        .execute_slots(&slots, 1.0, &[Value::Boolean(false), Value::Boolean(false)])
        .unwrap();
    for (warnings, unnamed, source) in [
        (
            named.diagnostics(),
            named.instance_path(0),
            named.instance_path(1),
        ),
        (
            slot.diagnostics(),
            slot.instance_path(0),
            slot.instance_path(1),
        ),
    ] {
        let [warning] = warnings else {
            panic!("expected one Assert: {warnings:?}")
        };
        assert_eq!(
            warning.code,
            crate::RuntimeWarningCode::AssertConditionFalse
        );
        assert_eq!(warning.block_index, 1);
        assert_eq!(unnamed, None);
        assert_eq!(source, Some(SOURCE));
    }
}

#[test]
fn scrambled_connector_ids_refuse_before_execution() {
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(
        "CDL.Reals.Add",
        &[ValueType::Real; 2],
        &[ValueType::Real],
        vec![],
    );
    let mut model = builder.finish();
    model.external_inputs = inputs;
    model.connectors[0].id = ConnectorId(1);
    model.connectors[1].id = ConnectorId(0);
    let mut engine = Engine::new();
    let error = engine.build_model_in_memory(model, None).unwrap_err();
    let OcError::Validate { source: error } = error else {
        panic!("wrong refusal: {error:?}")
    };
    assert_eq!(error.diagnostics.len(), 2);
    assert!(
        error
            .diagnostics
            .iter()
            .all(|d| d.message.contains("connector id invariant"))
    );
}

fn fanout(types: &[ValueType], class: &str, params: Vec<(Arc<str>, Value)>) -> ModelGraph {
    let mut builder = Mb::new();
    let (_, inputs, _) = builder.block(class, types, &[ValueType::Real], params);
    let mut model = builder.finish();
    for &id in &inputs {
        model.connectors[id.0 as usize].iri = Some(Arc::from("urn:point#u"));
    }
    model.external_inputs = inputs;
    model
}

#[test]
fn heterogeneous_fanout_refuses_during_load() {
    let mut engine = Engine::new();
    let model = fanout(
        &[ValueType::Real, ValueType::Boolean],
        "CDL.Reals.Ramp",
        vec![
            rp("raisingSlewRate", 2.0),
            rp("fallingSlewRate", -3.0),
            rp("Td", 0.1),
        ],
    );
    let error = engine.build_model_in_memory(model, None).unwrap_err();
    assert!(
        matches!(&error, OcError::Load { detail }
        if detail.starts_with("model projection failed: duplicate point DomainKey")
            && detail.contains("urn:point#u")),
        "{error:?}"
    );
}

#[test]
fn one_logical_input_stages_every_homogeneous_target_on_each_transition() {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(fanout(&[ValueType::Real; 2], "CDL.Reals.Add", vec![]), None)
        .unwrap();
    let binding = engine.io.input_binding("urn:point#u").unwrap();
    assert_eq!(binding.targets.len(), 2);
    for target in &binding.targets {
        assert_eq!(
            engine.model.connectors[target.0 as usize].value_type,
            ValueType::Real
        );
    }
    for value in [4.0, -2.0, 0.0] {
        let prepared = engine
            .prepare_frame(0.0, &[("urn:point#u", Value::Real(value))])
            .unwrap();
        engine.execute_frame(prepared).unwrap();
        assert!(
            engine
                .get_output("conn#2")
                .unwrap()
                .bit_eq(&Value::Real(value + value))
        );
        for id in [0, 1] {
            assert!(engine.state.values[id].bit_eq(&Value::Real(value)));
        }
    }
}
