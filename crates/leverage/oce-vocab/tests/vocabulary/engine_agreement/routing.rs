//! Routing through resolved, loaded ports. Expected slots are written in output order,
//! independent of the engine's selector, mask and matrix indexing code.

use oce_api::{ClassPortsError, CompletedFrame, DiagCode, RuntimeWarningCode, class_ports};

use super::{ROOT, Value, boolean, complete, loaded, real};
use Value::Integer as int;

// Reverse the endpoints on the next frame. A third Boolean pattern isolates the
// middle input too: no pair of slots can be interchanged without being noticed.
fn vectors() -> [(&'static str, Vec<[Value; 3]>); 3] {
    [
        (
            "Boolean",
            vec![
                [boolean(false), boolean(false), boolean(true)],
                [boolean(true), boolean(false), boolean(false)],
                [boolean(false), boolean(true), boolean(false)],
            ],
        ),
        (
            "Integer",
            vec![[int(7), int(26), int(-5)], [int(-5), int(26), int(7)]],
        ),
        (
            "Real",
            vec![
                [real(-3.25), real(11.5), real(2.75)],
                [real(2.75), real(11.5), real(-3.25)],
            ],
        ),
    ]
}

fn inputs([a, b, c]: &[Value; 3]) -> [(&'static str, Value); 3] {
    [("u_1", a.clone()), ("u_2", b.clone()), ("u_3", c.clone())]
}

fn check(path: &str, frame: &CompletedFrame, expected: &[(&str, &Value)], clamped: bool) {
    assert_eq!(frame.outputs().len(), expected.len(), "{path}");
    for (slot, want) in expected {
        let id = format!("{ROOT}.{slot}Out");
        let (_, got) = frame
            .outputs()
            .iter()
            .find(|(name, _)| *name == id)
            .unwrap_or_else(|| panic!("{path}: missing {id}"));
        assert!(
            got.bit_eq(want),
            "{path} {slot}: {got:?}, expected {want:?}"
        );
    }
    assert_eq!(frame.diagnostics().len(), usize::from(clamped), "{path}");
    if clamped {
        let warning = &frame.diagnostics()[0];
        assert_eq!(warning.code, RuntimeWarningCode::ExtractorIndexClamped);
        assert_eq!(warning.block, path);
    }
}

fn refused(path: &str, params: &[(&str, Value)], subject: &str) {
    let error = class_ports(path, params).expect_err("invalid shape");
    let ClassPortsError::InvalidParameters { diagnostics, .. } = error else {
        panic!("{path}: {error:?}");
    };
    assert_eq!(diagnostics.len(), 1, "{path}: {diagnostics:?}");
    assert_eq!(diagnostics[0].code, DiagCode::ParameterOutOfRange);
    assert!(
        diagnostics[0].message.contains(subject),
        "{path}: {diagnostics:?}"
    );
}

#[test]
fn fixed_selectors_repeat_and_omissions_use_the_output_position() {
    for (kind, rows) in vectors() {
        let path = format!("CDL.Routing.{kind}ExtractSignal");
        let shape = [("nin", int(3)), ("nout", int(4))];
        refused(&path, &shape, "extract_4");
        let mut params = shape.to_vec();
        params.push(("extract_4", int(0)));
        refused(&path, &params, "extract_4");
        params[2].1 = int(2);
        let mut repaired = loaded(&path, &params);
        params.extend([
            ("extract_1", int(3)),
            ("extract_2", int(1)),
            ("extract_3", int(3)),
        ]);
        let mut repeated = loaded(&path, &params);
        for (k, row @ [a, b, c]) in rows.iter().enumerate() {
            let input = inputs(row);
            check(
                &path,
                &complete(&mut repaired, k as f64, &input),
                &[("y_1", a), ("y_2", b), ("y_3", c), ("y_4", b)],
                false,
            );
            check(
                &path,
                &complete(&mut repeated, k as f64, &input),
                &[("y_1", c), ("y_2", a), ("y_3", c), ("y_4", b)],
                false,
            );
        }
    }
}

#[test]
fn live_index_warns_only_outside_the_two_endpoints() {
    for (kind, rows) in vectors() {
        let path = format!("CDL.Routing.{kind}Extractor");
        refused(&path, &[("nin", int(0))], "nin");
        let mut engine = loaded(&path, &[("nin", int(3))]);
        for (k, row @ [a, b, c]) in rows.iter().enumerate() {
            for (index, want, warns) in [
                (0, a, true),
                (1, a, false),
                (2, b, false),
                (3, c, false),
                (4, c, true),
            ] {
                let mut input = inputs(row).to_vec();
                input.push(("index", int(index)));
                let frame = complete(&mut engine, (5 * k) as f64 + index as f64, &input);
                check(&path, &frame, &[("y", want)], warns);
            }
        }
    }
}

#[test]
fn omitted_mask_entries_keep_their_inputs_in_source_order() {
    for (kind, rows) in vectors() {
        let path = format!("CDL.Routing.{kind}VectorFilter");
        let mut params = vec![("nin", int(3)), ("nout", int(2))];
        refused(&path, &params, "msk");
        params.push(("msk_2", boolean(false)));
        let mut filter = loaded(&path, &params);
        params.push(("msk_1", boolean(false)));
        refused(&path, &params, "msk");
        for (k, row @ [a, _, c]) in rows.iter().enumerate() {
            let frame = complete(&mut filter, k as f64, &inputs(row));
            check(&path, &frame, &[("y_1", a), ("y_2", c)], false);
        }
    }
}

#[test]
fn scalar_fan_out_tracks_each_frame_and_zero_resolves_no_outputs() {
    for (kind, values) in [
        ("Boolean", vec![boolean(false), boolean(true)]),
        ("Integer", vec![int(7), int(-5)]),
        ("Real", vec![real(-3.25), real(2.75), real(-0.0)]),
    ] {
        let path = format!("CDL.Routing.{kind}ScalarReplicator");
        let empty = class_ports(&path, &[("nout", int(0))]).unwrap();
        assert_eq!(empty.inputs.len(), 1);
        assert!(empty.outputs.is_empty());
        let mut engine = loaded(&path, &[("nout", int(3))]);
        for (k, u) in values.iter().enumerate() {
            let frame = complete(&mut engine, k as f64, &[("u", u.clone())]);
            check(&path, &frame, &[("y_1", u), ("y_2", u), ("y_3", u)], false);
        }
    }
}

#[test]
fn two_rows_each_repeat_all_three_columns_in_order() {
    for (kind, rows) in vectors() {
        let path = format!("CDL.Routing.{kind}VectorReplicator");
        let params = [("nin", int(3)), ("nout", int(2))];
        let ports = class_ports(&path, &params).unwrap();
        let names: Vec<_> = ports.outputs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["y_1_1", "y_1_2", "y_1_3", "y_2_1", "y_2_2", "y_2_3"]
        );
        let mut engine = loaded(&path, &params);
        for (k, row @ [a, b, c]) in rows.iter().enumerate() {
            let frame = complete(&mut engine, k as f64, &inputs(row));
            check(
                &path,
                &frame,
                &[
                    ("y_1_1", a),
                    ("y_1_2", b),
                    ("y_1_3", c),
                    ("y_2_1", a),
                    ("y_2_2", b),
                    ("y_2_3", c),
                ],
                false,
            );
        }
    }
}
