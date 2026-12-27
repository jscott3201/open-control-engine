//! Quantity spellings at the authoring and engine import boundaries.

use super::*;

#[test]
fn only_the_engine_reads_qudt_kinds_on_connectors() {
    let key = "qudt:hasQuantityKind";
    for context in [upstream_context(), json!({ "S231": S231 })] {
        for node in BOUNDARIES.into_iter().chain(PARAMETERS).chain([PORT]) {
            for value in [json!({ "@id": "q:Pressure" }), json!("Pressure")] {
                let valid_kind = value.is_object() && context.get("qudt").is_some();
                let doc = with(document(context.clone()), node, key, value);
                assert_eq!(refusal(&doc), unknown_key(node, key), "{node}");
                if PARAMETERS.contains(&node) {
                    engine(&doc).unwrap_or_else(|e| panic!("{node}: {e:?}"));
                } else if !valid_kind {
                    assert_eq!(
                        engine_refusal(&doc),
                        (DiagCode::MalformedDocument, Some(node.into()))
                    );
                } else if node == PORT {
                    // TSup drives this port and declares ThermodynamicTemperature.
                    assert_eq!(engine_refusal(&doc).0, DiagCode::UnitQuantityMismatch);
                } else {
                    engine(&doc).unwrap_or_else(|e| panic!("{node}: {e:?}"));
                }
            }
        }
    }
}

#[test]
fn a_units_quantity_stays_a_string_on_a_boundary_and_any_term_on_a_parameter() {
    // `S231:quantity` is read as before: no table.
    let node = json!({ "@id": "unit:K" });
    for boundary in BOUNDARIES {
        assert_eq!(
            refusal(&with(upstream(), boundary, "S231:quantity", node.clone())),
            wrong_shape(boundary, "S231:quantity")
        );
    }
    for parameter in PARAMETERS {
        let _ = imported(&with(upstream(), parameter, "S231:quantity", node.clone()));
    }
}
