//! The limit on the output cells of an Integer `TimeTable`, 2^53 in magnitude, through a file and
//! through a parameter change (issue #1509).
//!
//! Before it, a cell outside the range of a 64-bit Integer, such as `1e300`, loaded without a finding
//! and the block gave 0 for it in both execution modes. A cell of 2^63 came out one too small.

use crate::parameter_documents::{
    Param, document, load, loaded, outputs, param, source, table, typed, value,
};

use oce_api::{DiagCode, Diagnostic, Engine, OcError, Value};

const CLASS: &str = "CDL.Integers.Sources.TimeTable";
const BLOCK: &str = "http://example.org#S.blk";

/// Reals above the limit, as a file writes them and as a finding shows them.
const REFUSED: [(&str, &str); 4] = [
    ("9007199254740994.0", "9007199254740994"),
    ("9223372036854775808.0", "9.223372036854776e18"),
    ("1e300", "1e300"),
    ("1.7976931348623157e308", "1.7976931348623157e308"),
];

/// The levels 7 from 0 s and `cell` from 2 s, repeated every 4 s, given cell by cell.
fn cells(cell: &str) -> String {
    let real = |name: &str, number: &str| value(name, &typed(number, "double"));
    file(vec![
        real("table_1_1", "0"),
        real("table_1_2", "7"),
        real("table_2_1", "2"),
        value("table_2_2", cell),
    ])
}

/// The same table as one array, row by row.
fn array(cell: &str) -> String {
    file(vec![table("table", &format!("[0.0, 7.0, 2.0, {cell}]"))])
}

fn file(mut params: Vec<Param>) -> String {
    params.push(value("period", &typed("4", "double")));
    let mut shape = source(CLASS, "Integer");
    shape.output.0 = "y_1";
    document(&shape, &params, &[])
}

/// The one finding, about `table_2_2`, with the value and the limit.
fn assert_finding(findings: &[Diagnostic], shown: &str) {
    let [finding] = findings else {
        panic!("{shown}: {findings:?}");
    };
    assert_eq!(finding.code, DiagCode::ParameterOutOfRange);
    assert_eq!(finding.severity.as_str(), "error");
    assert_eq!(finding.subject.as_deref(), Some(BLOCK));
    assert_eq!(
        finding.message,
        format!(
            "table value `table_2_2` on block `{CLASS}` must encode an Integer from \
             -9007199254740992 to 9007199254740992; got {shown}"
        )
    );
}

fn stopped() -> Engine {
    let mut engine = loaded(&cells("3.0"));
    engine.halt().expect("halts");
    engine
}

fn assert_runs(engine: &mut Engine, level: i64) {
    let [first, second] = [7, level].map(Value::Integer);
    let expected = [first.clone(), second.clone(), first, second];
    assert_eq!(outputs(engine, &[1.0, 2.0, 5.0, 7.0], None), expected);
}

#[test]
fn a_file_with_a_cell_above_the_limit_is_refused() {
    for (number, shown) in REFUSED {
        for sign in ["", "-"] {
            let number = format!("{sign}{number}");
            let shown = format!("{sign}{shown}");
            for file in [
                cells(&number),
                cells(&typed(&number, "double")),
                array(&number),
            ] {
                let Err(refused) = load(&file) else {
                    panic!("{number} loads\n{file}");
                };
                assert_finding(refused.diagnostics(), &shown);
            }
        }
    }
}

#[test]
fn a_file_with_a_cell_at_the_limit_runs_as_written() {
    for (number, level) in [
        ("9007199254740992.0", 1_i64 << 53),
        ("-9007199254740992.0", -(1_i64 << 53)),
        ("9007199254740991.0", (1_i64 << 53) - 1),
    ] {
        for file in [
            cells(number),
            cells(&typed(number, "double")),
            array(number),
        ] {
            let (report, _) = Engine::new().load_cxf(file.as_bytes()).expect("loads");
            assert_eq!(report.warnings, [], "{number}");
            assert_runs(&mut loaded(&file), level);
        }
    }
}

/// `set_param` and `set_params` give the finding of a load, and the table before them stays.
#[test]
fn a_change_to_a_cell_above_the_limit_is_refused_and_changes_nothing() {
    let path = format!("{BLOCK}.table_2_2");
    let first = format!("{BLOCK}.table_1_2");
    for (number, shown) in REFUSED {
        for sign in [1.0, -1.0] {
            let number = sign * number.parse::<f64>().expect("a Real");
            let shown = format!("{}{shown}", if sign < 0.0 { "-" } else { "" });
            let mut engine = stopped();
            let one = engine.set_param(&path, Value::Real(number));
            let Err(error @ OcError::ParamRange { .. }) = one else {
                panic!("{shown}: {one:?}");
            };
            assert_finding(error.diagnostics(), &shown);
            let list = [(&*first, Value::Real(1.0)), (&*path, Value::Real(number))];
            let several = engine.set_params(&list);
            let Err(error @ OcError::ParamsRefused { .. }) = several else {
                panic!("{shown}: {several:?}");
            };
            assert_finding(error.diagnostics(), &shown);
            assert!(param(&engine, "table_1_2").bit_eq(&Value::Real(7.0)));
            assert!(param(&engine, "table_2_2").bit_eq(&Value::Real(3.0)));
            assert!(engine.resume().expect("resumes").warnings.is_empty());
            assert_runs(&mut engine, 3);
        }
    }
}

#[test]
fn a_change_to_a_cell_at_the_limit_runs_as_written() {
    let path = format!("{BLOCK}.table_2_2");
    for level in [1_i64 << 53, -(1_i64 << 53)] {
        #[expect(clippy::cast_precision_loss, reason = "2^53 is exact")]
        let number = Value::Real(level as f64);
        let mut engine = stopped();
        engine.set_param(&path, number.clone()).expect("accepted");
        assert!(engine.resume().expect("resumes").warnings.is_empty());
        assert_runs(&mut engine, level);
        let mut engine = stopped();
        let report = engine.set_params(&[(&*path, number)]).expect("accepted");
        assert_eq!(report.findings, []);
        assert!(engine.resume().expect("resumes").warnings.is_empty());
        assert_runs(&mut engine, level);
    }
}
