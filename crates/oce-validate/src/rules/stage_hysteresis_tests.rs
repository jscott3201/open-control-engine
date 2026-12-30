//! `Stage.h` against the two limits of its source, as the source writes them (issue #1346).
//!
//! `Stage.mo` declares `h` with `min=0.001/n` and `max=0.5/n`. The check divides too. It used to
//! compare `h * n` with 0.001 and 0.5, and the product rounds differently. That check was wrong on both
//! sides: for some `n` it let the double just outside a limit pass, and for some `n` from 16767 on it
//! refused the lower limit itself. It never refused the upper one: 0.5 is a power of two, so the
//! rounding of `0.5/n` moves the product by at most half a step above 0.5, and that rounds back to it.

use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{ParamTable, Value};

use crate::validate_block_parameters;

const STAGE: &str = "CDL.Integers.Stage";

/// What the check says about a `Stage` with `n` and `h`.
fn findings(n: i64, h: Value) -> Vec<Diagnostic> {
    let values = [
        ("n", Value::Integer(n)),
        ("holdDuration", Value::Real(1.0)),
        ("h", h),
    ];
    let params = ParamTable {
        values: values.map(|(name, value)| (Arc::from(name), value)).into(),
    };
    match validate_block_parameters(STAGE, &params) {
        Ok(report) => {
            assert_eq!(report.warnings, []);
            Vec::new()
        }
        Err(error) => error.diagnostics,
    }
}

fn is_accepted(n: i64, h: f64) -> bool {
    let found = findings(n, Value::Real(h));
    let codes: Vec<_> = found.iter().map(|found| found.code).collect();
    assert!(
        codes.is_empty() || codes == [DiagCode::ParameterOutOfRange],
        "{n} {h:e}: {found:?}"
    );
    codes.is_empty()
}

#[test]
fn both_limits_are_accepted_and_one_step_outside_each_is_refused() {
    let (mut below, mut above) = (0, 0);
    for n in 1..=1000 {
        let count = n as f64;
        let (least, most) = (0.001 / count, 0.5 / count);
        for h in [least, least.next_up(), most.next_down(), most] {
            assert!(is_accepted(n, h), "n = {n}, h = {h:e}");
        }
        for h in [least.next_down(), most.next_up()] {
            assert!(!is_accepted(n, h), "n = {n}, h = {h:e}");
        }
        // What a check of the product would have said there.
        below += usize::from(least.next_down() * count >= 0.001);
        above += usize::from(most.next_up() * count <= 0.5);
    }
    assert_eq!((below, above), (239, 189), "the counts of such n");
}

/// Beyond the 1000 of the test above, the product of the lower limit and `n` can round to below 0.001,
/// and the check of the product then refused the limit. Of the three `n`, 1049 has a product that lets
/// the double below the limit pass, and the other two have one that refuses the limit.
#[test]
fn the_limits_of_a_large_number_of_stages_are_not_judged_by_the_product() {
    for (n, passes_below, refuses_the_limit) in [
        (1049, true, false),
        (16_767, false, true),
        (2_132_209, false, true),
    ] {
        let count = n as f64;
        let (least, most) = (0.001 / count, 0.5 / count);
        assert_eq!(least.next_down() * count >= 0.001, passes_below, "{n}");
        assert_eq!(least * count < 0.001, refuses_the_limit, "{n}");
        assert!(most * count <= 0.5, "{n}");
        assert!(is_accepted(n, least) && is_accepted(n, most), "{n}");
        assert!(!is_accepted(n, least.next_down()), "{n}");
        assert!(!is_accepted(n, most.next_up()), "{n}");
    }
}

#[test]
fn a_refusal_shows_the_value_and_the_two_limits_and_not_the_product() {
    for (n, h, limits) in [
        (
            5,
            (0.001 / 5.0_f64).next_down(),
            "0.0002 <= h <= 0.1; got 0.00019999999999999998",
        ),
        (
            3,
            (0.5 / 3.0_f64).next_up(),
            "0.0003333333333333333 <= h <= 0.16666666666666666; got 0.16666666666666669",
        ),
        (1, 0.6, "0.001 <= h <= 0.5; got 0.6"),
        // The limits are written in the short form too.
        (1000, 1.0, "1e-6 <= h <= 0.0005; got 1"),
        (4, 0.0, "0.00025 <= h <= 0.125; got 0"),
        (4, -0.0, "0.00025 <= h <= 0.125; got -0"),
        (4, 5e-324, "0.00025 <= h <= 0.125; got 5e-324"),
        (
            4,
            f64::MAX,
            "0.00025 <= h <= 0.125; got 1.7976931348623157e308",
        ),
    ] {
        let found = findings(n, Value::Real(h));
        let texts: Vec<_> = found.iter().map(|found| found.message.as_str()).collect();
        let expected = format!(
            "parameter `h` on block `CDL.Integers.Stage` must satisfy 0.001/n <= h <= 0.5/n, which \
             is {limits}"
        );
        assert_eq!(texts, [expected]);
    }
    for h in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let found = findings(4, Value::Real(h));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].code, DiagCode::NonFiniteParameter);
    }
}

/// The largest numbers of stages, of which some are not exact as a Real.
#[test]
fn a_number_of_stages_past_the_exact_reals_still_has_limits() {
    for n in [1 << 20, 1 << 53, (1 << 53) + 1, i64::MAX] {
        let (least, most) = (0.001 / n as f64, 0.5 / n as f64);
        assert!(is_accepted(n, least) && is_accepted(n, most), "{n}");
        assert!(!is_accepted(n, least.next_down()), "{n}");
        assert!(!is_accepted(n, most.next_up()), "{n}");
        // The hysteresis that the class works out itself.
        assert!(is_accepted(n, 0.02 / n as f64), "{n}");
    }
}

/// A number of stages below 1 divides into no limit, so it is the one finding.
#[test]
fn a_refused_number_of_stages_says_nothing_about_the_hysteresis() {
    for n in [0, -1, i64::MIN] {
        for h in [0.02, 0.0, -0.3, 1.0] {
            let found = findings(n, Value::Real(h));
            let texts: Vec<_> = found.iter().map(|found| found.message.as_str()).collect();
            let expected =
                format!("parameter `n` on block `CDL.Integers.Stage` must be >= 1; got {n}");
            assert_eq!(texts, [expected], "h = {h}");
        }
    }
}
