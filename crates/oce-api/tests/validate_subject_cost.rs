//! Peak memory of combined-bound findings: the model owns the complete boundary paths.

use std::sync::Arc;

use allocation_counter::measure;
use oce_diag::DiagCode;
use oce_model::{
    Attrs, BlockId, BlockInstance, BoundaryInput, Connector, ConnectorId, Dir, ModelGraph,
    ParamTable, RealAttrs, ValueType,
};

/// Each of the eight paths has a lower bound on its boundary and an incompatible upper bound
/// on its child connector. Neither declaration is crossed on its own.
fn validator_peak(path_bytes: usize) -> u64 {
    let mut graph = ModelGraph::new();
    for i in 0..8 {
        let path: Arc<str> = format!("{i}{}", "x".repeat(path_bytes - 1)).into();
        let id = ConnectorId(i);
        let mut input = Connector::new(id, BlockId(0), Dir::In, ValueType::Real, i)
            .with_attrs(Attrs::Real(RealAttrs {
                max: Some(1.0),
                ..RealAttrs::default()
            }))
            .unwrap();
        input.iri = Some(Arc::clone(&path));
        graph.connectors.push(input);
        graph.external_inputs.push(id);
        graph.boundary_inputs.push(BoundaryInput {
            iri: path,
            attrs: Attrs::Real(RealAttrs {
                min: Some(2.0),
                ..RealAttrs::default()
            }),
        });
    }
    graph.blocks.push(BlockInstance {
        id: BlockId(0),
        class_iri: "X".into(),
        instance_iri: None,
        inputs: graph.external_inputs.clone(),
        outputs: Vec::new(),
        params: ParamTable::default(),
        decl_order: 0,
    });
    let mut result = None;
    let info = measure(|| result = Some(oce_validate::validate(&graph)));
    let found = result.unwrap().unwrap_err().diagnostics;
    assert_eq!(found.len(), graph.boundary_inputs.len());
    for (i, diagnostic) in found.iter().enumerate() {
        assert_eq!(diagnostic.code, DiagCode::CrossedBounds);
        assert!(diagnostic.message.starts_with("the combined S231:min"));
        assert_eq!(
            diagnostic.subject.as_deref().unwrap(),
            format!("{i}{}…", "x".repeat(508))
        );
    }
    info.bytes_max
}

#[test]
fn combined_bound_findings_hold_no_copy_of_the_undisplayed_path() {
    // Both models have the same shape, message bytes and 512-byte displayed subjects. With
    // the graphs built outside the measurement, *zero* additional peak bytes are needed for
    // the longer paths. Use the shortest truncated path's peak as the platform-local bound.
    let control = validator_peak(513);
    let long = validator_peak(8 * 1024);
    assert!(
        long <= control,
        "8 KiB path peak {long}, 513-byte path peak {control}"
    );
}
