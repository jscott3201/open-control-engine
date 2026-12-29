//! A manually enumerated signal oracle independent of CXF orientation and grouping.
use super::common::*;
use oce_model::{BoundaryInput, SignalEndpoint};

#[test]
fn an_explicit_opposite_end_can_rescue_a_one_sided_integer_range() {
    for (lo, hi) in [
        (2_147_483_648, 2_147_483_649),
        (-2_147_483_650, -2_147_483_649),
    ] {
        let mut graph = ModelGraph::new();
        graph.connectors = vec![
            int_conn(
                0,
                0,
                Dir::Out,
                IntAttrs {
                    min: Some(lo),
                    max: None,
                },
            ),
            int_conn(
                1,
                1,
                Dir::In,
                IntAttrs {
                    min: None,
                    max: Some(hi),
                },
            ),
        ];
        graph.connections.push(conn_edge(0, 1));
        let _ = unify_attributes(&mut graph).unwrap();
        for connector in &graph.connectors {
            let attrs = connector.attrs.as_integer().unwrap();
            assert_eq!((attrs.min, attrs.max), (Some(lo), Some(hi)));
        }
        graph.connectors[1].attrs = Attrs::Integer(IntAttrs {
            min: None,
            max: Some(i64::from(i32::MAX)),
        });
        let error = unify_attributes(&mut graph).unwrap_err();
        assert_eq!(codes(&error.diagnostics), [DiagCode::BoundMismatch]);
    }
}

fn signal() -> ModelGraph {
    let mut model = ModelGraph::new();
    model.boundary_inputs.push(BoundaryInput {
        iri: "urn:root".into(),
        attrs: Attrs::Real(RealAttrs {
            unit: Some("K".into()),
            display_unit: Some("degC".into()),
            ..Default::default()
        }),
    });
    for i in 0..3 {
        let mut port = real_conn(
            i,
            i,
            Dir::In,
            RealAttrs {
                min: (i == 1).then_some(-0.0),
                quantity: (i == 0).then(|| "TemperatureDifference".into()),
                ..Default::default()
            },
        );
        port.iri = Some("urn:root".into());
        model.connectors.push(port);
        model.external_inputs.push(ConnectorId(i));
    }
    model.signals.push(vec![
        SignalEndpoint {
            root: None,
            declarations: Vec::new(),
            iri: "urn:inner".into(),
            connector: Some(ConnectorId(2)),
            erased: None,
        },
        SignalEndpoint {
            root: None,
            declarations: Vec::new(),
            iri: "urn:nested".into(),
            connector: None,
            erased: Some(Attrs::Real(RealAttrs {
                max: Some(5.0),
                nominal: Some(2.0),
                display_unit: Some("degF".into()),
                ..Default::default()
            })),
        },
    ]);
    model
}
#[test]
fn the_whole_star_shares_four_fields_but_no_display_or_nominal() {
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut m = signal();
        m.external_inputs = order.map(ConnectorId).to_vec();
        for _ in 0..2 {
            let warnings = unify_attributes(&mut m).unwrap().warnings;
            assert_eq!(codes(&warnings), [DiagCode::DisplayUnitDivergence]);
            assert_eq!(warnings[0].subject.as_deref(), Some("urn:root"));
            for a in m
                .connectors
                .iter()
                .map(|c| &c.attrs)
                .chain([&m.boundary_inputs[0].attrs])
            {
                let a = a.as_real().unwrap();
                assert_eq!(a.unit(), "K");
                assert_eq!(a.quantity.as_deref(), Some("TemperatureDifference"));
                assert_eq!(a.min.map(f64::to_bits), Some((-0.0_f64).to_bits()));
                assert_eq!(a.max.map(f64::to_bits), Some(5.0_f64.to_bits()));
                assert!(a.nominal.is_none());
            }
            assert!(
                m.connectors
                    .iter()
                    .all(|c| c.attrs.as_real().unwrap().display_unit.is_none())
            );
            assert_eq!(
                m.boundary_inputs[0].attrs.as_real().unwrap().display_unit(),
                "degC"
            );
        }
    }
}
#[test]
fn erased_only_conflict_and_late_structural_failure_are_transactional() {
    let mut m = signal();
    m.signals.push(
        [("urn:z", 0.), ("urn:a", -0.)]
            .map(|(iri, min)| SignalEndpoint {
                root: None,
                declarations: Vec::new(),
                iri: iri.into(),
                connector: None,
                erased: Some(Attrs::Real(RealAttrs {
                    min: Some(min),
                    ..Default::default()
                })),
            })
            .to_vec(),
    );
    let before = format!("{m:?}");
    let err = unify_attributes(&mut m).unwrap_err();
    assert_eq!(codes(&err.diagnostics), [DiagCode::BoundMismatch]);
    assert_eq!(err.diagnostics[0].subject.as_deref(), Some("urn:a"));
    assert_eq!(before, format!("{m:?}"));
    m.signals.pop();
    m.connections.push(conn_edge(999, 999));
    let before = format!("{m:?}");
    let err = unify_and_validate(&mut m).unwrap_err();
    assert!(codes(&err.diagnostics).contains(&DiagCode::MalformedDocument));
    assert_eq!(before, format!("{m:?}"));
}
