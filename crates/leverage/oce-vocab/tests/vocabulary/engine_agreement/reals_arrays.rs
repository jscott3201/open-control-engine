//! Hand-computed reductions and maps; output names matter independently of emission order.
use super::{Engine, ROOT, Value, assert_real, boolean, complete, frame, loaded, one_block, real};
use Value::Integer as int;
use oce_api::{CheckedLoadError, ClassPortsError, ExecutionMode, OcError, class_ports};

fn vector([a, b, c]: [f64; 3]) -> [(&'static str, Value); 3] {
    [("u_1", real(a)), ("u_2", real(b)), ("u_3", real(c))]
}

#[test]
fn empty_vectors_distinguish_zero_from_nonfinite_identities() {
    for (path, values, extreme, identity) in [
        (
            "CDL.Reals.MultiMax",
            [-8., -2., -5.],
            -2.,
            f64::NEG_INFINITY,
        ),
        ("CDL.Reals.MultiMin", [8., 2., 5.], 2., f64::INFINITY),
    ] {
        let mut engine = loaded(path, &[("nin", int(3))]);
        assert_real(&frame(&mut engine, 0., &vector(values), "y"), extreme);
        let empty = [("nin", int(0))];
        assert!(
            matches!(Engine::new().load_cxf(&one_block(path,&empty,None)),
            Err(OcError::CheckedLoad { reason: CheckedLoadError::EmptyExtremum {class,index:0, ..}, .. }) if class==path)
        );
        let mut reference = Engine::with_execution_mode(ExecutionMode::Reference);
        let _ = reference.load_cxf(&one_block(path, &empty, None)).unwrap();
        assert_real(&frame(&mut reference, 0., &[], "y"), identity);
    }
}

#[test]
fn unspecified_weights_are_one_and_empty_sums_are_zero() {
    let path = "CDL.Reals.MultiSum";
    let mut engine = loaded(path, &[("nin", int(3)), ("k_2", real(-2.))]);
    assert_real(&frame(&mut engine, 0., &vector([4., 3., 5.]), "y"), 3.);
    assert_real(&frame(&mut engine, 1., &vector([3., 4., 5.]), "y"), 0.);
    assert_real(
        &frame(&mut loaded(path, &[("nin", int(0))]), 0., &[], "y"),
        0.,
    );
    assert!(matches!(
        class_ports(path, &[("nin", int(-1))]),
        Err(ClassPortsError::InvalidParameters { .. })
    ));
}

fn outputs(
    path: &str,
    params: &[(&str, Value)],
    inputs: &[(&str, Value)],
    values: &[f64],
    indices: &[i64],
) {
    let result = complete(&mut loaded(path, params), 0., inputs);
    assert_eq!(result.outputs().len(), values.len() + indices.len());
    let get = |port: &str, i: usize| {
        &result
            .outputs()
            .iter()
            .find(|(id, _)| *id == format!("{ROOT}.{port}_{}Out", i + 1))
            .unwrap()
            .1
    };
    for (i, &y) in values.iter().enumerate() {
        assert_real(get("y", i), y);
    }
    for (i, &j) in indices.iter().enumerate() {
        assert!(matches!(get("yIdx", i), int(slot) if *slot == j));
    }
}

#[test]
fn gain_rows_drive_outputs_and_columns_select_inputs() {
    let path = "CDL.Reals.MatrixGain";
    let k = [
        ("K_1_1", real(1.)),
        ("K_1_2", real(2.)),
        ("K_1_3", real(0.)),
        ("K_2_1", real(-1.)),
        ("K_2_2", real(0.)),
        ("K_2_3", real(3.)),
    ];
    outputs(path, &k, &vector([4., 3., 5.]), &[10., 11.], &[]);
    // Swap the first two slots: 3 + 2*4 and -3 + 3*5.
    outputs(path, &k, &vector([3., 4., 5.]), &[11., 12.], &[]);
    outputs(path, &[], &vector([4., 3., 5.])[..2], &[4., 3.], &[]);
    assert!(matches!(
        class_ports(path, &k[..5]),
        Err(ClassPortsError::InvalidParameters { .. })
    ));
}

#[test]
fn nonsquare_extrema_change_width_with_the_axis() {
    let matrix = [
        ("u_1_1", real(4.)),
        ("u_1_2", real(-2.)),
        ("u_1_3", real(7.)),
        ("u_2_1", real(1.)),
        ("u_2_2", real(9.)),
        ("u_2_3", real(-3.)),
    ];
    for (path, axis, rows, cols) in [
        ("CDL.Reals.MatrixMax", "rowMax", [7., 9.], [4., 9., 7.]),
        ("CDL.Reals.MatrixMin", "rowMin", [-2., -3.], [1., -2., -3.]),
    ] {
        for flag in [true, false] {
            let params = [("nRow", int(2)), ("nCol", int(3)), (axis, boolean(flag))];
            outputs(
                path,
                &params,
                &matrix,
                if flag { &rows } else { &cols },
                &[],
            );
        }
        assert!(matches!(
            class_ports(path, &[("nRow", int(0)), ("nCol", int(3))]),
            Err(ClassPortsError::InvalidParameters { .. })
        ));
    }
}

#[test]
fn sorted_indices_point_back_to_the_original_slots() {
    let path = "CDL.Reals.Sort";
    let u = vector([4., -2., 7.]);
    outputs(path, &[("nin", int(3))], &u, &[-2., 4., 7.], &[2, 1, 3]);
    // Swapping the endpoints changes provenance, not the sorted values.
    let swapped = vector([7., -2., 4.]);
    outputs(
        path,
        &[("nin", int(3))],
        &swapped,
        &[-2., 4., 7.],
        &[2, 3, 1],
    );
    outputs(
        path,
        &[("nin", int(3)), ("ascending", boolean(false))],
        &u,
        &[7., 4., -2.],
        &[3, 1, 2],
    );
    outputs(
        path,
        &[("nin", int(3)), ("ascending", boolean(false))],
        &swapped,
        &[7., 4., -2.],
        &[1, 3, 2],
    );
    let empty = class_ports(path, &[("nin", int(0))]).unwrap();
    assert!(empty.inputs.is_empty() && empty.outputs.is_empty());
}
