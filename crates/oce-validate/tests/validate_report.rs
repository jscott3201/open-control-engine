//! [`ValidateReport`], the result of the seven calls that can warn (issue #1392): the compiler warns
//! about one that is not used after `?`, and it holds every finding of the call, in the pinned order.

// Each `drops_…` below compiles only while the lint fires on its dropped report: an `#[expect]`
// that nothing meets is an error here.
#![deny(unfulfilled_lint_expectations)]

use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{
    Attrs, BlockId, BlockInstance, Connection, Connector, ConnectorId, Dir, ModelGraph, ParamTable,
    RealAttrs, Value, ValueType,
};
use oce_validate::{
    RefusedParameters, ValidateReport, ValidationError, unify_and_validate, unify_attributes,
    validate, validate_block_parameters, validate_changed_parameters, validate_instance_parameters,
    validate_model_parameters,
};

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_validate(model: &ModelGraph) -> Result<(), ValidationError> {
    validate(model)?;
    Ok(())
}

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_validate_block_parameters(params: &ParamTable) -> Result<(), ValidationError> {
    validate_block_parameters(HYSTERESIS, params)?;
    Ok(())
}

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_validate_instance_parameters(block: &BlockInstance) -> Result<(), ValidationError> {
    validate_instance_parameters(block)?;
    Ok(())
}

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_validate_changed_parameters(block: &BlockInstance) -> Result<(), RefusedParameters> {
    validate_changed_parameters(block)?;
    Ok(())
}

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_validate_model_parameters(model: &ModelGraph) -> Result<(), ValidationError> {
    validate_model_parameters(model, |_| None)?;
    Ok(())
}

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_unify_attributes(model: &mut ModelGraph) -> Result<(), ValidationError> {
    unify_attributes(model)?;
    Ok(())
}

#[expect(unused_must_use, reason = "the report is dropped on purpose")]
fn drops_unify_and_validate(model: &mut ModelGraph) -> Result<(), ValidationError> {
    unify_and_validate(model)?;
    Ok(())
}

const HYSTERESIS: &str = "CDL.Reals.Hysteresis";
const STAGE: &str = "CDL.Integers.Stage";
const CONSTANT: &str = "CDL.Reals.Sources.Constant";
const GAIN: &str = "CDL.Reals.MultiplyByParameter";

fn table<const N: usize>(values: [(&str, Value); N]) -> ParamTable {
    ParamTable {
        values: values.map(|(name, value)| (Arc::from(name), value)).into(),
    }
}

/// A `Hysteresis` with equal bounds, which warns.
fn equal_bounds() -> ParamTable {
    table([("uLow", Value::Real(1.0)), ("uHigh", Value::Real(1.0))])
}

/// Add a block named `iri` with one connector for each entry of `ports`. An input is a boundary
/// input of the model unless something is connected to it later. Gives the id of its first connector.
fn add(
    model: &mut ModelGraph,
    iri: &str,
    class: &str,
    params: ParamTable,
    ports: &[(Dir, ValueType, &str)],
) -> u32 {
    let block = BlockId(model.blocks.len() as u32);
    let first = model.connectors.len() as u32;
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    for &(dir, value_type, display_unit) in ports {
        let id = ConnectorId(model.connectors.len() as u32);
        let mut connector = Connector::new(id, block, dir, value_type, id.0);
        connector.iri = Some(Arc::from(format!("{iri}.{}", id.0)));
        if value_type == ValueType::Real {
            let attrs = RealAttrs {
                display_unit: (!display_unit.is_empty()).then(|| Arc::from(display_unit)),
                ..RealAttrs::default()
            };
            connector = connector.with_attrs(Attrs::Real(attrs)).expect("Real");
        }
        model.connectors.push(connector);
        match dir {
            Dir::In => inputs.push(id),
            Dir::Out => outputs.push(id),
        }
    }
    model.blocks.push(BlockInstance {
        id: block,
        class_iri: Arc::from(class),
        inputs,
        outputs,
        params,
        decl_order: block.0,
        instance_iri: Some(Arc::from(iri)),
    });
    first
}

/// A sound model with two warnings from unification and two about parameters. Each pair stands in
/// the model in the reverse of the order of its findings, and the subjects of unification sort after
/// those of the blocks, so the four sorted by subject are not in the order of
/// [`unify_and_validate`].
fn advised() -> ModelGraph {
    let mut model = ModelGraph::default();
    for (iri, class, params, output) in [
        ("urn:b", HYSTERESIS, equal_bounds(), ValueType::Boolean),
        (
            "urn:a",
            STAGE,
            table([("n", Value::Integer(2)), ("holdDuration", Value::Real(0.0))]),
            ValueType::Integer,
        ),
    ] {
        let ports = [(Dir::In, ValueType::Real, ""), (Dir::Out, output, "")];
        let input = add(&mut model, iri, class, params, &ports);
        model.external_inputs.push(ConnectorId(input));
    }
    for (source, sink) in [("urn:z2", "urn:z4"), ("urn:z1", "urn:z3")] {
        let k = || table([("k", Value::Real(1.0))]);
        let from = [(Dir::Out, ValueType::Real, "degC")];
        let from = add(&mut model, source, CONSTANT, k(), &from);
        let to = [
            (Dir::In, ValueType::Real, "degF"),
            (Dir::Out, ValueType::Real, ""),
        ];
        let to = add(&mut model, sink, GAIN, k(), &to);
        model.connections.push(Connection {
            from: ConnectorId(from),
            to: ConnectorId(to),
        });
    }
    model
}

/// The texts are written out, as release 0.14.0 gives them.
fn equal_bounds_warning(subject: &str) -> Diagnostic {
    Diagnostic::warning(
        DiagCode::ParameterOutOfRange,
        "parameters `uLow` and `uHigh` on block `CDL.Reals.Hysteresis` are equal; the interval \
         they bound collapses to a single value",
    )
    .with_subject(subject)
}

fn zero_hold_warning(subject: &str) -> Diagnostic {
    Diagnostic::warning(
        DiagCode::StageZeroHold,
        "`holdDuration` on block `CDL.Integers.Stage` is 0, so `y` can latch for good and stop \
         following `u`, as in the source `Stage.mo`: at `pre_y_start` if `u` starts outside \
         [-h, h], at the top stage `n`, or at 0 after `u < 0`; set a hold longer than zero, such \
         as one frame period, to re-arm the block after each change",
    )
    .with_subject(subject)
}

fn display_unit_warning(subject: &str) -> Diagnostic {
    Diagnostic::warning(
        DiagCode::DisplayUnitDivergence,
        "connected cluster members declare divergent displayUnit values [\"degC\", \"degF\"]; \
         non-computational, advisory only (§7.17, R13.3)",
    )
    .with_subject(subject)
}

#[test]
fn a_dropped_report_warns_and_leaves_the_result_of_the_call() {
    let mut model = advised();
    let block = model.blocks[0].clone();
    drops_validate(&model).unwrap();
    drops_validate_block_parameters(&block.params).unwrap();
    drops_validate_instance_parameters(&block).unwrap();
    drops_validate_changed_parameters(&block).unwrap();
    drops_validate_model_parameters(&model).unwrap();
    drops_unify_attributes(&mut model).unwrap();
    drops_unify_and_validate(&mut model).unwrap();
}

#[test]
fn each_call_on_a_model_reports_every_warning_in_the_pinned_order() {
    let parameters = [zero_hold_warning("urn:a"), equal_bounds_warning("urn:b")];
    let units = [
        display_unit_warning("urn:z1.7"),
        display_unit_warning("urn:z2.4"),
    ];
    let model = advised();
    assert_eq!(validate(&model).unwrap().warnings, parameters);
    let report = validate_model_parameters(&model, |_| None).unwrap();
    assert_eq!(report.warnings, parameters);
    assert_eq!(unify_attributes(&mut advised()).unwrap().warnings, units);
    // The findings of unification stand first, whatever their subjects.
    let report = unify_and_validate(&mut advised()).unwrap();
    assert_eq!(report.warnings, [units, parameters].concat());
}

#[test]
fn each_call_on_one_block_reports_its_warning() {
    let block = advised().blocks[0].clone();
    let named = [equal_bounds_warning("urn:b")];
    let report = validate_instance_parameters(&block).unwrap();
    assert_eq!(report.warnings, named);
    let report = validate_changed_parameters(&block).unwrap();
    assert_eq!(report.warnings, named);
    // This call has no name for the block.
    let report = validate_block_parameters(HYSTERESIS, &block.params).unwrap();
    assert_eq!(report.warnings, [equal_bounds_warning("block#0")]);
}

/// `validate_model_parameters` takes a shorter way when there are fewer than two findings to order.
#[test]
fn a_model_with_one_finding_about_its_parameters_reports_it() {
    let mut model = advised();
    model.blocks.remove(1);
    let report = validate_model_parameters(&model, |_| None).unwrap();
    assert_eq!(report.warnings, [equal_bounds_warning("urn:b")]);

    // The same way refuses: `uLow` above `uHigh` is an error.
    model.blocks[0].params = table([("uLow", Value::Real(2.0)), ("uHigh", Value::Real(1.0))]);
    let refused = validate_model_parameters(&model, |_| None).unwrap_err();
    let [error] = refused.diagnostics.as_slice() else {
        panic!("one error, got {refused:?}");
    };
    assert!(error.is_error());
    assert_eq!(error.subject.as_deref(), Some("urn:b"));
}

#[test]
fn a_call_with_nothing_to_say_gives_the_empty_report() {
    let empty: ValidateReport = unify_and_validate(&mut ModelGraph::default()).unwrap();
    assert_eq!(empty.warnings, []);
    assert_eq!(ValidateReport::default().warnings, []);
}
