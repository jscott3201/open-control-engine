//! The grouping behind the agreement check of [`super`], and what it costs.

use super::*;

#[test]
fn joined_indices_share_a_representative_and_others_do_not() {
    let mut groups = Groups::of(8);
    for (a, b) in [(0, 1), (2, 3), (1, 3), (5, 6), (6, 5), (4, 4)] {
        groups.join(a, b);
    }
    let representative: Vec<usize> = (0..8).map(|index| groups.representative(index)).collect();
    assert!(representative[..4].iter().all(|r| *r == representative[0]));
    assert_eq!(representative[5], representative[6]);
    let distinct: std::collections::BTreeSet<usize> = representative.iter().copied().collect();
    assert_eq!(distinct.len(), 4, "{representative:?}");
    // No index is its own group's representative unless it stands for it.
    assert_eq!(groups.representative(7), 7);
    assert_eq!(groups.representative(4), 4);
}

#[test]
fn a_chain_joined_in_the_worst_order_stays_shallow() {
    // Union by size with path halving: joining a chain end to end, in either order, leaves
    // every index within a few hops of its representative, so the grouping is near linear in
    // the edge list whatever order a document writes its edges in.
    const COUNT: usize = 1 << 16;
    for reversed in [false, true] {
        let mut groups = Groups::of(COUNT);
        for index in 1..COUNT {
            if reversed {
                groups.join(COUNT - index, COUNT - index - 1);
            } else {
                groups.join(index - 1, index);
            }
        }
        let deepest = (0..COUNT)
            .map(|start| {
                let (mut hops, mut index) = (0, start);
                while groups.parent[index] != index {
                    index = groups.parent[index];
                    hops += 1;
                }
                hops
            })
            .max()
            .expect("an index");
        assert!(deepest <= 16, "{deepest} hops (reversed: {reversed})");
        let root = groups.representative(0);
        assert!((0..COUNT).all(|index| groups.representative(index) == root));
    }
}

/// A root whose one input drives `count` nested composites, each passing it to one gain; every
/// nested input declares the unit `K` when `nested_declares`, every gain's input `K`, and the
/// last gain's input `leaf_unit`.
fn fan_out(count: usize, leaf_unit: &str, nested_declares: bool) -> Vec<u8> {
    use serde_json::json;
    let id = |local: String| format!("http://example.org#F.{local}");
    let reference = |local: String| json!({ "@id": id(local) });
    let mut graph = vec![
        json!({
            "@id": "http://example.org#F",
            "@type": "S231:Block",
            "S231:containsBlock":
                (0..count).map(|i| reference(format!("c{i}"))).collect::<Vec<_>>(),
            "S231:hasInput": reference("u".to_owned())
        }),
        json!({
            "@id": id("u".to_owned()),
            "@type": "S231:RealInput",
            "S231:isConnectedTo":
                (0..count).map(|i| reference(format!("c{i}.u"))).collect::<Vec<_>>()
        }),
    ];
    for i in 0..count {
        let leaf = if i + 1 == count { leaf_unit } else { "K" };
        graph.extend([
            json!({
                "@id": id(format!("c{i}")),
                "@type": "http://example.org#Vendor.Stage",
                "S231:containsBlock": reference(format!("c{i}.g")),
                "S231:hasInput": reference(format!("c{i}.u"))
            }),
            if nested_declares {
                json!({
                    "@id": id(format!("c{i}.u")),
                    "@type": "S231:RealInput",
                    "S231:unit": "K",
                    "S231:isConnectedTo": reference(format!("c{i}.g.u"))
                })
            } else {
                json!({
                    "@id": id(format!("c{i}.u")),
                    "@type": "S231:RealInput",
                    "S231:isConnectedTo": reference(format!("c{i}.g.u"))
                })
            },
            json!({
                "@id": id(format!("c{i}.g")),
                "@type": "http://example.org#Buildings.Controls.OBC.CDL.Reals.MultiplyByParameter",
                "S231:hasParameter": reference(format!("c{i}.g.k")),
                "S231:hasInput": reference(format!("c{i}.g.u")),
                "S231:hasOutput": reference(format!("c{i}.g.y"))
            }),
            json!({ "@id": id(format!("c{i}.g.k")), "S231:value": 2.0 }),
            json!({ "@id": id(format!("c{i}.g.u")), "@type": "S231:RealInput", "S231:unit": leaf }),
            json!({ "@id": id(format!("c{i}.g.y")), "@type": "S231:RealOutput" }),
        ]);
    }
    serde_json::to_vec(&json!({
        "@context": { "S231": "http://data.ashrae.org/S231#" },
        "@graph": graph
    }))
    .expect("serialize")
}

#[test]
fn nested_bound_survives_exactly_one_parse_and_evaluation() {
    use serde_json::json;
    let mut doc: serde_json::Value = serde_json::from_slice(&fan_out(1, "K", true)).unwrap();
    doc["@graph"][3]["S231:min"] = json!("1+2");
    for (leaf, fuel, mismatch) in [
        (4, 6, true),
        (4, 20, true),
        (3, 6, false),
        (3, 20, false),
        (3, 2, false),
        (3, 5, false),
    ] {
        doc["@graph"][6]["S231:min"] = json!(leaf);
        let bytes = serde_json::to_vec(&doc).unwrap();
        let result =
            oce_expr::with_eval_budget(fuel, || crate::import_cxf(&bytes, &Default::default()));
        if fuel >= 6 {
            let (mut graph, _) = result.expect("both declarations survive import");
            let validation = oce_validate::unify_attributes(&mut graph);
            if mismatch {
                let errors = validation.unwrap_err().diagnostics;
                assert_eq!(errors.len(), 1);
                assert_eq!(errors[0].code, DiagCode::BoundMismatch);
                assert_eq!(errors[0].subject.as_deref(), Some("http://example.org#F.u"));
            } else {
                let _ = validation.expect("equal bounds");
            }
            continue;
        }
        let Err(crate::CxfError::Validation {
            diagnostics: errors,
        }) = result
        else {
            panic!("bound lost: leaf={leaf}, fuel={fuel}");
        };
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code, DiagCode::GroundingFailed);
        assert_eq!(
            errors[0].subject.as_deref(),
            Some("http://example.org#F.c0.u")
        );
        assert_eq!(
            errors[0].message.contains("too expensive"),
            !mismatch,
            "{errors:?}"
        );
    }
}

#[test]
fn unmaterialized_input_cannot_hide_a_comparison_budget_failure() {
    use serde_json::json;
    let mut doc: serde_json::Value = serde_json::from_slice(&fan_out(1, "K", true)).unwrap();
    let graph = doc["@graph"].as_array_mut().unwrap();
    // The nested declaration activates agreement checking. A second root input's
    // only target is pruned, so it is an authored endpoint but never materialized.
    graph[0]["S231:hasInput"] = json!([{"@id":"http://example.org#F.u"},{"@id":"urn:F.extra"}]);
    graph[0]["S231:hasParameter"] = json!({"@id":"urn:F.flag"});
    graph[0]["S231:containsBlock"]
        .as_array_mut()
        .unwrap()
        .push(json!({"@id":"urn:F.off"}));
    graph.extend([
        json!({"@id":"urn:F.flag","S231:value":false}),
        json!({"@id":"urn:F.extra","@type":"S231:RealInput","S231:min":"1+2",
            "S231:isConnectedTo":{"@id":"urn:F.off.u"}}),
        json!({"@id":"urn:F.off","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Abs",
            "S231:isConditionalComponent":true,"S231:conditionalExpression":"flag",
            "S231:hasInput":{"@id":"urn:F.off.u"}}),
        json!({"@id":"urn:F.off.u","@type":"S231:RealInput"}),
    ]);
    let bytes = serde_json::to_vec(&doc).unwrap();
    let load =
        |fuel| oce_expr::with_eval_budget(fuel, || crate::import_cxf(&bytes, &Default::default()));
    // Five for the guard and six for exactly one erased-root bound read.
    let (model, _) = load(11).expect("enough fuel for the only read");
    assert!(
        model
            .boundary_inputs
            .iter()
            .all(|port| &*port.iri != "urn:F.extra")
    );
    for fuel in [7, 10] {
        let Err(crate::CxfError::Validation {
            diagnostics: findings,
        }) = load(fuel)
        else {
            panic!("discarded comparison failure at {fuel}");
        };
        let errors: Vec<_> = findings.iter().filter(|d| d.is_error()).collect();
        assert_eq!(errors.len(), 1, "{findings:?}");
        assert_eq!(errors[0].code, DiagCode::GroundingFailed);
        assert_eq!(errors[0].subject.as_deref(), Some("urn:F.extra"));
        assert!(errors[0].message.contains("too expensive"));
    }
}

#[test]
fn peer_bound_budget_failure_is_reported_once() {
    let mut doc: serde_json::Value = serde_json::from_slice(&fan_out(1, "K", true)).unwrap();
    doc["@graph"][3]["S231:min"] = serde_json::json!(3);
    doc["@graph"][6]["S231:min"] = serde_json::json!("1+2");
    let bytes = serde_json::to_vec(&doc).unwrap();
    for fuel in [2, 5, 6, 12] {
        let result =
            oce_expr::with_eval_budget(fuel, || crate::import_cxf(&bytes, &Default::default()));
        if fuel == 12 {
            let _ = result.expect("comparison and ordinary connector read both fit");
            continue;
        }
        let Err(crate::CxfError::Validation {
            diagnostics: errors,
        }) = result
        else {
            panic!("unpaid peer bound, fuel={fuel}");
        };
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].subject.as_deref(),
            Some("http://example.org#F.c0.g.u")
        );
        assert_eq!(errors[0].code, DiagCode::GroundingFailed);
        assert!(errors[0].message.contains("too expensive"));
    }
}

#[test]
fn thousands_of_nested_ports_form_one_signal_and_refuse_once() {
    const COUNT: usize = 2_048;
    let options = crate::ResolveOptions::default();

    let agreeing = fan_out(COUNT, "K", true);
    let (mut graph, _) = crate::import_cxf(&agreeing, &options).unwrap();
    assert_eq!(
        graph
            .signals
            .iter()
            .filter(|s| s.len() == 2 * COUNT + 1)
            .count(),
        1
    );
    let _ = oce_validate::unify_attributes(&mut graph).expect("every declaration agrees");

    let conflicting = fan_out(COUNT, "degC", true);
    let (mut graph, _) = crate::import_cxf(&conflicting, &options).unwrap();
    let diags = oce_validate::unify_attributes(&mut graph)
        .unwrap_err()
        .diagnostics;
    assert_eq!(diags.len(), 1, "one refusal for the group");
    assert_eq!(diags[0].code, DiagCode::UnitQuantityMismatch);
    assert_eq!(diags[0].subject.as_deref(), Some("http://example.org#F.u"));
}

#[test]
fn undeclared_nested_ports_connect_the_leaf_declarations_to_the_root() {
    let bytes = fan_out(64, "K", false);
    let (mut graph, _) = crate::import_cxf(&bytes, &crate::ResolveOptions::default()).unwrap();
    let _ = oce_validate::unify_attributes(&mut graph).unwrap();
    assert_eq!(
        graph.boundary_inputs[0].attrs.as_real().unwrap().unit(),
        "K"
    );
}

#[test]
fn one_long_source_is_retained_once_and_shared_across_fan_out() {
    const COUNT: usize = 1024;
    let mut doc: serde_json::Value = serde_json::from_slice(&fan_out(COUNT, "K", false)).unwrap();
    let kind = format!("urn:kind:{}", "x".repeat(4096));
    doc["@context"]["kind"] = serde_json::json!("http://qudt.org/schema/qudt#hasQuantityKind");
    doc["@graph"][1]["kind"] = serde_json::json!({"@id":kind});
    let bytes = serde_json::to_vec(&doc).unwrap();
    let (mut graph, _) = crate::import_cxf(&bytes, &Default::default()).unwrap();
    let _ = oce_validate::unify_and_validate(&mut graph).unwrap();
    let source = graph.boundary_inputs[0]
        .attrs
        .as_real()
        .unwrap()
        .quantity
        .as_ref()
        .unwrap();
    assert_eq!(source.as_ref(), kind);
    assert_eq!(graph.external_inputs.len(), COUNT);
    for id in &graph.external_inputs {
        let effective = graph.connectors[id.0 as usize]
            .attrs
            .as_real()
            .unwrap()
            .quantity
            .as_ref()
            .unwrap();
        assert!(Arc::ptr_eq(source, effective));
    }
    let declarations: Vec<_> = graph
        .signals
        .iter()
        .flatten()
        .flat_map(|e| &e.declarations)
        .collect();
    assert_eq!(declarations.len(), COUNT + 1);
    assert_eq!(
        declarations
            .iter()
            .filter(|d| d.key.as_ref() == "kind")
            .count(),
        1
    );
    assert!(
        declarations
            .iter()
            .map(|d| d.token.len() + d.key.len())
            .sum::<usize>()
            <= bytes.len()
    );
}
