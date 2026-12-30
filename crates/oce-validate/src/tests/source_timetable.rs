//! TimeTable source parameter and resolved-signature validation tests.

use super::common::*;

fn table(cells: &[(usize, usize, f64)]) -> Vec<(Arc<str>, Value)> {
    cells
        .iter()
        .map(|(row, col, value)| (Arc::from(format!("table_{row}_{col}")), Value::Real(*value)))
        .collect()
}

fn valid_real_table() -> Vec<(Arc<str>, Value)> {
    table(&[
        (1, 1, 0.0),
        (1, 2, 1.0),
        (1, 3, 10.0),
        (2, 1, 1.0),
        (2, 2, 2.0),
        (2, 3, 20.0),
        (3, 1, 2.0),
        (3, 2, 3.0),
        (3, 3, 30.0),
    ])
}

#[test]
fn time_table_sources_resolve_vector_outputs_from_table_columns() {
    let real = one_block_model(
        "CDL.Reals.Sources.TimeTable",
        &[],
        &[ValueType::Real, ValueType::Real],
        valid_real_table(),
    );
    assert!(
        validate(&real)
            .expect("valid Real TimeTable")
            .warnings
            .is_empty()
    );

    let mut integer_params = table(&[
        (1, 1, 0.0),
        (1, 2, 1.0),
        (1, 3, -2.0),
        (2, 1, 2.0),
        (2, 2, 2.0),
        (2, 3, -3.0),
    ]);
    integer_params.push(rp("period", 4.0));
    let integer = one_block_model(
        "CDL.Integers.Sources.TimeTable",
        &[],
        &[ValueType::Integer, ValueType::Integer],
        integer_params,
    );
    assert!(
        validate(&integer)
            .expect("valid Integer TimeTable")
            .warnings
            .is_empty()
    );

    let mut logical_params = table(&[
        (1, 1, 0.0),
        (1, 2, 0.0),
        (1, 3, 1.0),
        (2, 1, 2.0),
        (2, 2, 1.0),
        (2, 3, 0.0),
    ]);
    logical_params.push(rp("period", 4.0));
    let logical = one_block_model(
        "CDL.Logical.Sources.TimeTable",
        &[],
        &[ValueType::Boolean, ValueType::Boolean],
        logical_params,
    );
    assert!(
        validate(&logical)
            .expect("valid Logical TimeTable")
            .warnings
            .is_empty()
    );
}

#[test]
fn time_table_rejects_missing_incomplete_and_malformed_table_params() {
    let missing = one_block_model(
        "CDL.Reals.Sources.TimeTable",
        &[],
        &[ValueType::Real],
        vec![],
    );
    let err = validate(&missing).expect_err("table is required");
    assert_eq!(
        codes(&err.diagnostics),
        vec![DiagCode::MissingRequiredParameter]
    );

    let incomplete = one_block_model(
        "CDL.Reals.Sources.TimeTable",
        &[],
        &[ValueType::Real],
        vec![
            rp("table_1_1", 0.0),
            rp("table_1_2", 1.0),
            rp("table_2_1", 1.0),
        ],
    );
    let err = validate(&incomplete).expect_err("rectangular table is required");
    assert_eq!(codes(&err.diagnostics), vec![DiagCode::ParameterOutOfRange]);
    assert!(err.diagnostics[0].message.contains("table_2_2"));

    let malformed = one_block_model(
        "CDL.Reals.Sources.TimeTable",
        &[],
        &[ValueType::Real],
        vec![
            rp("table_1", 0.0),
            rp("table_1_2_3", 1.0),
            rp("table_0_1", 0.0),
            rp("table_1_1", 0.0),
            rp("table_1_2", 1.0),
        ],
    );
    let err = validate(&malformed).expect_err("bad table element names fail");
    assert_eq!(
        codes(&err.diagnostics),
        vec![
            DiagCode::ParameterOutOfRange,
            DiagCode::ParameterOutOfRange,
            DiagCode::ParameterOutOfRange,
        ]
    );
}

#[test]
fn real_time_table_rejects_bad_time_shape_enums_and_offsets() {
    let mut nonmonotonic = valid_real_table();
    nonmonotonic
        .iter_mut()
        .find(|(name, _)| name.as_ref() == "table_3_1")
        .expect("valid table has a third time row")
        .1 = Value::Real(0.5);
    let m = one_block_model(
        "CDL.Reals.Sources.TimeTable",
        &[],
        &[ValueType::Real, ValueType::Real],
        nonmonotonic,
    );
    let err = validate(&m).expect_err("time column must be nondecreasing");
    assert!(err.diagnostics[0].message.contains("nondecreasing"));

    let mut bad_periodic = table(&[(1, 1, 0.0), (1, 2, 1.0), (2, 1, 0.0), (2, 2, 2.0)]);
    bad_periodic.push(rp("offset_2", 0.0));
    bad_periodic.push((Arc::from("offset_bad"), Value::Real(0.0)));
    let m = one_block_model(
        "CDL.Reals.Sources.TimeTable",
        &[],
        &[ValueType::Real],
        bad_periodic,
    );
    let err = validate(&m).expect_err("degenerate periodic range and bad offset fail");
    assert!(
        err.diagnostics
            .iter()
            .any(|diag| diag.message.contains("positive time range"))
    );
    assert!(
        err.diagnostics
            .iter()
            .any(|diag| diag.message.contains("offset_2"))
    );
    assert!(
        err.diagnostics
            .iter()
            .any(|diag| diag.message.contains("offset_bad"))
    );

    let mut bad_enum = valid_real_table();
    bad_enum.push((Arc::from("smoothness"), Value::Integer(99)));
    let m = one_block_model(
        "CDL.Reals.Sources.TimeTable",
        &[],
        &[ValueType::Real, ValueType::Real],
        bad_enum,
    );
    let err = validate(&m).expect_err("bad smoothness enum fails");
    assert!(err.diagnostics[0].message.contains("smoothness"));
}

#[test]
fn integer_and_logical_time_tables_reject_typed_value_and_period_errors() {
    let mut bad_integer = table(&[(1, 1, 0.0), (1, 2, 1.5), (2, 1, 2.0), (2, 2, 2.0)]);
    bad_integer.push(rp("period", 4.0));
    let m = one_block_model(
        "CDL.Integers.Sources.TimeTable",
        &[],
        &[ValueType::Integer],
        bad_integer,
    );
    let err = validate(&m).expect_err("Integer TimeTable values must encode integers");
    assert!(err.diagnostics[0].message.contains("Integer"));

    let mut bad_logical = table(&[(1, 1, 0.0), (1, 2, 0.5), (2, 1, 2.0), (2, 2, 1.0)]);
    bad_logical.push(rp("period", 4.0));
    let m = one_block_model(
        "CDL.Logical.Sources.TimeTable",
        &[],
        &[ValueType::Boolean],
        bad_logical,
    );
    let err = validate(&m).expect_err("Logical TimeTable values must encode 0 or 1");
    assert!(err.diagnostics[0].message.contains("Boolean"));

    let mut bad_period = table(&[(1, 1, 1.0), (1, 2, 1.0), (2, 1, 4.0), (2, 2, 2.0)]);
    bad_period.push(rp("period", 4.0));
    let m = one_block_model(
        "CDL.Integers.Sources.TimeTable",
        &[],
        &[ValueType::Integer],
        bad_period,
    );
    let err = validate(&m).expect_err("periodic step table must start at zero and fit period");
    assert!(
        err.diagnostics
            .iter()
            .any(|diag| diag.message.contains("start at time 0"))
    );
    assert!(
        err.diagnostics
            .iter()
            .any(|diag| diag.message.contains("smaller than `period`"))
    );
}

/// 2^53, the largest magnitude of an output cell of an Integer table, and the Real above it.
const LIMIT: f64 = 9_007_199_254_740_992.0;
const ABOVE: f64 = 9_007_199_254_740_994.0;

/// The findings about a table of `class` with the output cells `first` and `second`.
fn cell_findings(
    class: &str,
    output: ValueType,
    first: Value,
    second: Value,
) -> Vec<(DiagCode, String)> {
    let mut values = table(&[(1, 1, 0.0), (2, 1, 2.0)]);
    values.push((Arc::from("table_1_2"), first));
    values.push((Arc::from("table_2_2"), second));
    if class != "CDL.Reals.Sources.TimeTable" {
        values.push(rp("period", 4.0));
    }
    match validate(&one_block_model(class, &[], &[output], values)) {
        Ok(report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            Vec::new()
        }
        Err(refused) => {
            let findings = refused.diagnostics.into_iter();
            findings.map(|found| (found.code, found.message)).collect()
        }
    }
}

#[test]
fn an_integer_table_cell_is_accepted_to_2_pow_53_and_refused_above_it() {
    let class = "CDL.Integers.Sources.TimeTable";
    let judge = |first, second| cell_findings(class, ValueType::Integer, first, second);
    assert_eq!(ABOVE.to_bits(), LIMIT.to_bits() + 1, "no Real is between");
    for sign in [1.0, -1.0] {
        for accepted in [LIMIT, LIMIT - 1.0, 0.0] {
            let found = judge(Value::Real(sign * accepted), Value::Real(1.0));
            assert_eq!(found, [], "{accepted}");
        }
        let prefix = if sign < 0.0 { "-" } else { "" };
        for (refused, shown) in [
            (ABOVE, "9007199254740994"),
            (9_223_372_036_854_775_808.0, "9.223372036854776e18"),
            (1e300, "1e300"),
            (f64::MAX, "1.7976931348623157e308"),
        ] {
            let text = |cell: &str| {
                format!(
                    "table value `{cell}` on block `{class}` must encode an Integer from \
                     -9007199254740992 to 9007199254740992; got {prefix}{shown}"
                )
            };
            let found = judge(Value::Real(sign * refused), Value::Real(1.0));
            assert_eq!(found, [(DiagCode::ParameterOutOfRange, text("table_1_2"))]);
            // Each cell has its own finding.
            let found = judge(Value::Real(sign * refused), Value::Real(sign * refused));
            assert_eq!(
                found,
                ["table_1_2", "table_2_2"].map(|cell| (DiagCode::ParameterOutOfRange, text(cell)))
            );
        }
    }
}

/// A cell given as an Integer has the same limit, by the rule about an Integer on a Real parameter, and
/// one finding: also where its Real is 2^53 itself, and where its Real is above it.
#[test]
fn an_integer_table_cell_given_as_an_integer_has_the_same_limit_and_one_finding() {
    let class = "CDL.Integers.Sources.TimeTable";
    let judge = |cell| {
        cell_findings(
            class,
            ValueType::Integer,
            Value::Integer(cell),
            Value::Real(1.0),
        )
    };
    let limit = 1_i64 << 53;
    for accepted in [limit, -limit] {
        assert_eq!(judge(accepted), [], "{accepted}");
    }
    for refused in [
        limit + 1,
        limit + 2,
        limit + 3,
        -limit - 1,
        -limit - 3,
        i64::MAX,
        i64::MIN,
    ] {
        let text = format!(
            "parameter `table_1_2` on block `{class}` binds the Integer {refused} to a Real \
             parameter; an Integer above 2^53 in magnitude is not exact as a Real"
        );
        assert_eq!(judge(refused), [(DiagCode::ParameterOutOfRange, text)]);
    }
}

/// The limit is about output cells of the Integer table alone.
#[test]
fn times_and_real_table_cells_have_no_integer_limit() {
    let real = cell_findings(
        "CDL.Reals.Sources.TimeTable",
        ValueType::Real,
        Value::Real(1e300),
        Value::Real(-ABOVE),
    );
    assert_eq!(real, []);
    let mut late = table(&[(1, 1, 0.0), (1, 2, 1.0), (2, 1, ABOVE), (2, 2, 2.0)]);
    late.push(rp("period", 1e300));
    let late = one_block_model(
        "CDL.Integers.Sources.TimeTable",
        &[],
        &[ValueType::Integer],
        late,
    );
    assert!(validate(&late).expect("a late time").warnings.is_empty());
}
