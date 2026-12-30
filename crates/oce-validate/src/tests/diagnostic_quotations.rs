//! Authored fields at their byte limits, through the validator's entry points.

use super::common::*;
use crate::validate_block_parameters;

/// The three-byte scalar straddles the cut. The leading tab expands after excerpting.
fn fields(start: &str, limit: usize) -> Vec<(String, String)> {
    let prefix = format!("{start}\t{}", "x".repeat(limit - 5 - start.len()));
    let shown = prefix.replace('\t', "\\u{0009}");
    [("界", "界"), ("界x", "界x"), ("界xy", "…")]
        .map(|(tail, expected)| (format!("{prefix}{tail}"), format!("{shown}{expected}")))
        .into()
}

#[test]
fn unchecked_class_names_parameter_names_and_subjects_are_identifiers() {
    for (raw, shown) in fields("", 512) {
        let block = |id, params| {
            let mut blk = block_with_params(id, &raw, &[], &[], params);
            blk.instance_iri = Some(raw.as_str().into());
            blk
        };
        let twice = block(0, vec![rp(&raw, 0.0), rp(&raw, 1.0)]);
        let model = ModelGraph {
            blocks: vec![twice, block(1, vec![rp(&raw, f64::NAN)])],
            ..ModelGraph::new()
        };
        let found = validate(&model).unwrap_err().diagnostics;
        assert_eq!(
            codes(&found),
            [DiagCode::DuplicateParameter, DiagCode::NonFiniteParameter]
        );
        assert!(found.iter().all(|d| d.subject.as_deref() == Some(&shown)));
        assert_eq!(
            found[0].message,
            format!("block `{shown}` carries duplicate parameter name `{shown}`")
        );
        assert_eq!(
            found[1].message,
            format!("parameter `{shown}` on block `{shown}` must be finite; got NaN")
        );
    }
}

#[test]
fn registered_classes_quote_the_authored_spelling_in_each_parameter_refusal() {
    for (class, prefix, reason) in [
        (
            "CDL.Reals.Sources.Constant",
            "",
            "is not a parameter of its class",
        ),
        ("CDL.Reals.MatrixGain", "K_", "must use one-based"),
        (
            "CDL.Reals.Sources.TimeTable",
            "table_",
            "must use one-based",
        ),
        (
            "CDL.Reals.Sources.TimeTable",
            "offset_",
            "must use one-based",
        ),
    ] {
        for (name, shown) in fields(prefix, 512) {
            let table = ParamTable {
                values: vec![rp(&name, 1.0), rp("table_1_2", 1.0)],
            };
            let found = validate_block_parameters(class, &table)
                .unwrap_err()
                .diagnostics;
            let expected = format!("parameter `{shown}` on block `{class}` {reason}");
            assert!(
                found.iter().any(|d| d.message.starts_with(&expected)),
                "{found:?}"
            );
        }
    }
}

#[test]
fn decimal_element_spellings_are_bounded_even_when_the_index_does_not_parse() {
    for size in [511, 512, 513] {
        for (prefix, reason) in [
            ("k_", "is outside resolved array length"),
            ("k_0", "spells an array element"),
        ] {
            let name = format!("{prefix}{}", "9".repeat(size - prefix.len()));
            let shown = if size <= 512 {
                name.clone()
            } else {
                format!("{}…", &name[..509])
            };
            let table = ParamTable {
                values: vec![(Arc::from("nin"), Value::Integer(1)), rp(&name, 0.0)],
            };
            let found = validate_block_parameters("CDL.Reals.MultiSum", &table)
                .unwrap_err()
                .diagnostics;
            assert!(found.iter().any(|d| d.message.starts_with(&format!(
                "parameter `{shown}` on block `CDL.Reals.MultiSum` {reason}"
            ))));
        }
    }
}

#[test]
fn enum_and_kind_refusals_quote_the_complete_fitting_parameter_name() {
    let class = "CDL.Reals.MultiSum";
    let invalid_enum = Value::Enum {
        class: oce_model::EnumClassId(0),
        ordinal: 0,
    };
    for (name, shown) in fields("", 512) {
        let table = ParamTable {
            values: vec![(name.into(), invalid_enum.clone())],
        };
        let found = validate_block_parameters(class, &table)
            .unwrap_err()
            .diagnostics;
        assert!(found.iter().any(|d| d.message
            == format!(
                "enum parameter `{shown}` on block `{class}` is outside its canonical descriptor"
            )));
    }
    // A catalog array template accepts only decimal digits here, even when the
    // index exceeds usize. The kind check and the index check both see the full name.
    for size in [511, 512, 513] {
        let name = format!("k_{}", "9".repeat(size - 2));
        let shown = if size > 512 {
            format!("{}…", &name[..509])
        } else {
            name.clone()
        };
        for (value, reason) in [
            (invalid_enum.clone(), "must have kind Real; got Enum"),
            (Value::Integer(i64::MAX), "binds the Integer"),
        ] {
            let table = ParamTable {
                values: vec![(name.as_str().into(), value)],
            };
            let found = validate_block_parameters(class, &table)
                .unwrap_err()
                .diagnostics;
            assert!(
                found.iter().any(|d| d
                    .message
                    .starts_with(&format!("parameter `{shown}` on block `{class}` {reason}"))),
                "{found:?}"
            );
        }
    }
}

#[test]
fn parseable_zero_padded_matrix_and_offset_names_keep_the_display_limit() {
    // After a successful numeric parse these paths cannot contain a non-ASCII scalar.
    // Leading zeroes let an arbitrarily long authored name still parse to a small index.
    for size in [511, 512, 513] {
        for (class, base, tail, reason) in [
            ("CDL.Reals.MatrixGain", "K_", "0_1", "is outside its matrix"),
            (
                "CDL.Reals.MatrixGain",
                "K_",
                "1_1",
                "must be a numeric real matrix element",
            ),
            (
                "CDL.Reals.Sources.TimeTable",
                "table_",
                "0_2",
                "must use positive one-based indexes",
            ),
            (
                "CDL.Reals.Sources.TimeTable",
                "offset_",
                "0",
                "is outside resolved offset length",
            ),
            (
                "CDL.Reals.Sources.TimeTable",
                "offset_",
                "1",
                "must be a numeric Real offset element",
            ),
        ] {
            let name = format!("{base}{}{tail}", "0".repeat(size - base.len() - tail.len()));
            let shown = if size > 512 {
                format!("{}…", &name[..509])
            } else {
                name.clone()
            };
            let table = ParamTable {
                values: vec![(name.into(), Value::Boolean(true)), rp("table_1_2", 1.0)],
            };
            let found = validate_block_parameters(class, &table)
                .unwrap_err()
                .diagnostics;
            assert!(
                found.iter().any(|d| d
                    .message
                    .starts_with(&format!("parameter `{shown}` on block `{class}` {reason}"))),
                "{found:?}"
            );
        }
    }
}

#[test]
fn unit_quantity_and_display_unit_compare_complete_labels_and_show_free_text() {
    // At byte 60, 界 straddles the cut at 61. The literal backslash and quote need
    // delimiter escapes; the backslash introduced by rendering the tab must stay single.
    let pad = "x".repeat(57);
    let prefix = format!("\\\"\t{pad}");
    let shown = format!(r#"\\\"\u{{0009}}{pad}"#);
    for (tail, first, second) in [("界", "界", "界z"), ("界x", "界x", "…"), ("界xy", "…", "…")]
    {
        let raw = format!("{prefix}{tail}");
        for attr in ["unit", "quantity", "displayUnit"] {
            let attrs = |label: &str| {
                let mut attrs = RealAttrs::default();
                let slot = match attr {
                    "unit" => &mut attrs.unit,
                    "quantity" => &mut attrs.quantity,
                    _ => &mut attrs.display_unit,
                };
                *slot = Some(Arc::from(label));
                attrs
            };
            // Even when both labels have the same excerpt, they conflict.
            let other = format!("{raw}z");
            let mut graph = ModelGraph {
                connectors: vec![
                    real_conn(0, 0, Dir::Out, attrs(&raw)),
                    real_conn(1, 1, Dir::In, attrs(&other)),
                ],
                connections: vec![conn_edge(0, 1)],
                ..ModelGraph::new()
            };
            let result = unify_attributes(&mut graph);
            let findings = if attr == "displayUnit" {
                result.expect("advisory").warnings
            } else {
                result.expect_err("conflict").diagnostics
            };
            assert_eq!(findings.len(), 1);
            assert!(findings[0].message.contains(&format!(
                "{attr} values [\"{shown}{first}\", \"{shown}{second}\"]"
            )));
        }
    }
}

#[test]
fn colliding_display_subjects_still_sort_by_complete_connector_identity() {
    let prefix = "x".repeat(512);
    let mut model = ModelGraph::new();
    for (i, name) in ["z", "a"].into_iter().enumerate() {
        let iri: Arc<str> = format!("{prefix}{name}").into();
        let mut connector = conn(i as u32, i as u32, Dir::Out, ValueType::Real);
        connector.iri = Some(iri.clone());
        model.connectors.push(connector);
        let mut blk = block_with_params(
            i as u32,
            "X",
            &[],
            &[i as u32],
            vec![rp(name, 0.0), rp(name, 1.0)],
        );
        blk.instance_iri = Some(iri);
        model.blocks.push(blk);
    }
    let found = validate(&model).unwrap_err().diagnostics;
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].subject, found[1].subject);
    assert!(found[0].message.ends_with("`z`") && found[1].message.ends_with("`a`"));
}
