//! The derivative time `Td/Nd` of the two PID controllers, value by value (issue #1401).
//!
//! Every verdict is held to the quotient that `PID.mo` gives to `T` of its `Derivative` and to the
//! floor that `Derivative.mo` puts under it: the pairs that are refused are those that the floor would
//! change.

use std::sync::Arc;

use oce_blocks::ParamRule;
use oce_diag::{DiagCode, Diagnostic, Severity};
use oce_model::{BlockId, BlockInstance, EnumClassId, ParamTable, Value};

use super::super::params_kinds::repeats_a_kind_finding;
use crate::validate_block_parameters;

type Values = Vec<(Arc<str>, Value)>;

const CLASSES: [&str; 2] = ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"];
/// The members of `SimpleController` in their order, and whether each has a derivative part.
const MODES: [(&str, bool); 4] = [("P", false), ("PI", false), ("PD", true), ("PID", true)];
/// `100*Constants.eps`.
const SMALLEST: f64 = 1e-13;

fn mode(member: &str) -> (Arc<str>, Value) {
    let index = MODES.iter().position(|(name, _)| *name == member);
    let ordinal = u32::try_from(index.expect("a member") + 1).expect("small");
    let class = EnumClassId::SIMPLE_CONTROLLER;
    (Arc::from("controllerType"), Value::Enum { class, ordinal })
}

/// A controller in the mode `member` with those of `Td` and `Nd` that are given.
fn values(member: &str, td: Option<f64>, nd: Option<f64>) -> Values {
    let given = [("Td", td), ("Nd", nd)];
    let given = given
        .into_iter()
        .filter_map(|(name, value)| Some((Arc::from(name), Value::Real(value?))));
    given.chain([mode(member)]).collect()
}

/// Every finding, warnings included.
fn findings(class: &str, values: Values) -> Vec<Diagnostic> {
    let checked = validate_block_parameters(class, &ParamTable { values });
    checked.map_or_else(|error| error.diagnostics, |report| report.warnings)
}

fn texts(findings: &[Diagnostic]) -> Vec<&str> {
    findings.iter().map(|each| each.message.as_str()).collect()
}

fn text(class: &str, pair: &str, left_out: &str) -> String {
    format!(
        "parameters `Td` and `Nd` on block `{class}` must satisfy Td/Nd >= 1e-13 where \
         `controllerType` is PD or PID; got {pair}; choose P or PI if no derivative is wanted{left_out}"
    )
}

/// One double to each side of the limit and the limit itself, for a wrong `Td` and for a wrong `Nd`,
/// with the other one left out and given.
#[test]
fn the_smallest_derivative_time_is_accepted_and_the_next_double_beyond_it_refused() {
    let nd_default = "; `Nd` is left out, so it has its default of 10";
    let td_default = "; `Td` is left out, so it has its default of 0.1";
    let (td, nd) = (1e-12_f64, 1e12_f64);
    for class in CLASSES {
        for member in ["PD", "PID"] {
            for (td, nd) in [
                (Some(td), None),
                (Some(td.next_up()), None),
                (None, Some(nd)),
                (None, Some(nd.next_down())),
                (Some(td), Some(10.0)),
                (Some(0.1), Some(nd)),
                // The smallest value that each has alone, where the other allows it.
                (Some(SMALLEST), Some(1.0)),
                (Some(SMALLEST), Some(SMALLEST)),
                (None, None),
            ] {
                assert_eq!(findings(class, values(member, td, nd)), [], "{td:?} {nd:?}");
            }
            for (td, nd, pair, left_out) in [
                (
                    Some(td.next_down()),
                    None,
                    "9.999999999999998e-13/10.0 = 9.999999999999998e-14",
                    nd_default,
                ),
                (Some(SMALLEST), None, "1e-13/10.0 = 1e-14", nd_default),
                (
                    None,
                    Some(nd.next_up()),
                    "0.1/1000000000000.0001 = 9.999999999999999e-14",
                    td_default,
                ),
                (
                    Some(td.next_down()),
                    Some(10.0),
                    "9.999999999999998e-13/10.0 = 9.999999999999998e-14",
                    "",
                ),
                (
                    Some(SMALLEST),
                    Some(1.0_f64.next_up()),
                    "1e-13/1.0000000000000002 = 9.999999999999998e-14",
                    "",
                ),
                (Some(1.0), Some(1e300), "1.0/1e300 = 1e-300", ""),
                // The quotient is below the smallest double and rounds to zero.
                (
                    Some(SMALLEST),
                    Some(1e300 * 1e8),
                    "1e-13/1e308 = 1e-321",
                    "",
                ),
            ] {
                let found = findings(class, values(member, td, nd));
                assert_eq!(texts(&found), [text(class, pair, left_out)], "{member}");
                assert_eq!(found[0].code, DiagCode::ParameterOutOfRange);
                assert_eq!(found[0].severity, Severity::Error);
                assert_eq!(found[0].replaced(), None, "no block runs on another value");
            }
        }
    }
}

/// The rounded quotient decides, and not the product `1e-13 * Nd`, which accepts these pairs.
#[test]
fn a_pair_that_the_product_would_accept_is_refused_by_the_quotient() {
    for (td, nd) in [(0.3, 3e12), (1.1e-12, 11.0)] {
        assert!(td >= SMALLEST * nd && td / nd < SMALLEST);
        for class in CLASSES {
            let found = findings(class, values("PD", Some(td), Some(nd)));
            assert_eq!(found.len(), 1, "{td:e}/{nd:e}: {found:?}");
            let below = findings(class, values("PD", Some(td), Some(nd.next_down())));
            assert_eq!(below, [], "{td:e}/{nd:e}");
        }
    }
}

/// `1e-11 / 100` is `1e-13` on paper and one double below it in `f64`. The source declares its limit
/// for the same rounded quotient.
#[test]
fn a_pair_whose_quotient_rounds_to_below_the_limit_is_refused() {
    let quotient = 1e-11_f64 / 100.0;
    assert_eq!(quotient.to_bits(), SMALLEST.next_down().to_bits());
    for class in CLASSES {
        let found = findings(class, values("PD", Some(1e-11), Some(100.0)));
        let pair = "1e-11/100.0 = 9.999999999999999e-14";
        assert_eq!(texts(&found), [text(class, pair, "")]);
        let above = values("PD", Some(1e-11_f64.next_up()), Some(100.0));
        assert_eq!(findings(class, above), []);
    }
}

/// Every mode against a grid of pairs that pass their own rules. In P and PI nothing is refused, and
/// in PD and PID exactly what the floor of `Derivative.mo` would change.
#[test]
fn a_pair_is_refused_exactly_where_the_source_would_put_another_time_in_place() {
    let near = |value: f64| [value.next_down(), value, value.next_up()];
    let tds = [1.1e-12, 5e-13, 1e-12, 3e-13, 7e-13, 0.1, 0.3, 0.7, 60.0].map(near);
    let tds: Vec<f64> = tds.into_iter().flatten().chain([SMALLEST, 1e300]).collect();
    let (mut refused, mut accepted) = (0, 0);
    for &td in &tds {
        // The divisors around the one that gives the limit, and two far from it.
        let nds = near(td / SMALLEST).into_iter().chain([10.0, 11.0, 1e300]);
        for nd in nds.filter(|nd| nd.is_finite()) {
            let time = td / nd;
            let floor_acts = time.max(SMALLEST).to_bits() != time.to_bits();
            for class in CLASSES {
                for (member, derivative) in MODES {
                    let found = findings(class, values(member, Some(td), Some(nd)));
                    let expected = usize::from(derivative && floor_acts);
                    assert_eq!(found.len(), expected, "{class} {member} {td:e}/{nd:e}");
                    refused += expected;
                    accepted += 1 - expected;
                }
            }
        }
    }
    assert!(refused > 200 && accepted > 400, "{refused} {accepted}");
}

/// The default of `controllerType` is PI.
#[test]
fn a_controller_without_a_derivative_part_has_no_limit_on_its_time() {
    for class in CLASSES {
        for (td, nd) in [(1e-13, 1e300), (1e-13, 10.0), (0.1, 1e15)] {
            for member in ["P", "PI"] {
                let found = findings(class, values(member, Some(td), Some(nd)));
                assert_eq!(found, [], "{class} {member}");
            }
            let mut left_out = values("PI", Some(td), Some(nd));
            left_out.pop();
            assert_eq!(findings(class, left_out), [], "{class}");
        }
    }
}

/// An Integer stands for its Real value.
#[test]
fn an_integer_operand_is_judged_as_its_real_value() {
    for class in CLASSES {
        for (nd, count) in [(1_000_000_000_000, 0), (1_000_000_000_001, 1)] {
            let mut given = values("PD", None, None);
            given.push((Arc::from("Nd"), Value::Integer(nd)));
            assert_eq!(findings(class, given).len(), count, "{class} {nd}");
        }
    }
}

/// A value that its own rule, its kind or the check for finite values refuses has that finding alone,
/// whichever of the two it is and wherever the quotient lies.
#[test]
fn a_wrong_operand_has_only_the_finding_of_its_own_rule() {
    let real = Value::Real;
    let below = "must be >= 0.0000000000001; got";
    let cases = [
        (real(SMALLEST.next_down()), below),
        (real(1e-14), below),
        (real(5e-324), below),
        (real(0.0), below),
        (real(-0.0), below),
        (real(-1.0), below),
        (real(-1e300), below),
        (Value::Integer(0), below),
        (real(f64::NAN), "finite"),
        (real(f64::INFINITY), "finite"),
        (real(f64::NEG_INFINITY), "finite"),
        (Value::Boolean(true), "must be numeric"),
        (Value::String(Arc::from("1")), "must be numeric"),
        (Value::Integer((1 << 53) + 1), "is not exact as a Real"),
        (Value::Integer(-(1 << 60)), "is not exact as a Real"),
    ];
    for class in CLASSES {
        for member in ["PD", "PID"] {
            for (wrong, other) in [("Td", "Nd"), ("Nd", "Td")] {
                for (value, words) in &cases {
                    // Left out, sound, and so that the quotient is below its limit too.
                    let far = if other == "Nd" { 1e300 } else { SMALLEST };
                    for beside in [None, Some(1.0), Some(far)] {
                        let mut given = values(member, None, None);
                        given.push((Arc::from(wrong), value.clone()));
                        given.extend(beside.map(|number| (Arc::from(other), real(number))));
                        for _ in 0..2 {
                            given.reverse();
                            let found = findings(class, given.clone());
                            let label = format!("{class} {given:?}: {found:?}");
                            assert_eq!(found.len(), 1, "{label}");
                            let message = &found[0].message;
                            assert!(message.contains(&format!("`{wrong}`")), "{label}");
                            assert!(message.contains(words), "{label}");
                            assert!(!message.contains("Td/Nd"), "{label}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn two_wrong_operands_have_a_finding_each_and_no_third() {
    for class in CLASSES {
        let found = findings(class, values("PID", Some(0.0), Some(-1.0)));
        let own = |name: &str, got: &str| {
            format!("parameter `{name}` on block `{class}` must be >= 0.0000000000001; got {got}")
        };
        assert_eq!(texts(&found), [own("Nd", "-1"), own("Td", "0")]);
    }
}

/// A mode that names no member, or is no member at all, has its own finding and says nothing of
/// the derivative part.
#[test]
fn a_wrong_mode_has_only_its_own_finding() {
    let member = |class, ordinal| Value::Enum { class, ordinal };
    let own = EnumClassId::SIMPLE_CONTROLLER;
    for class in CLASSES {
        for (value, code) in [
            (member(own, 0), DiagCode::ParameterOutOfRange),
            (member(own, 5), DiagCode::ParameterOutOfRange),
            (member(own, u32::MAX), DiagCode::ParameterOutOfRange),
            (Value::Integer(4), DiagCode::ParameterKindMismatch),
            (
                Value::String(Arc::from("PID")),
                DiagCode::ParameterKindMismatch,
            ),
            // The fourth member of the calendar enumeration is no controller.
            (
                member(EnumClassId::ZERO_TIME, 4),
                DiagCode::ParameterKindMismatch,
            ),
        ] {
            let mut given = values("PID", Some(SMALLEST), Some(1e300));
            given[2].1 = value.clone();
            let found = findings(class, given);
            assert_eq!(found.len(), 1, "{value:?}: {found:?}");
            assert_eq!(found[0].code, code, "{value:?}");
            assert!(found[0].message.contains("controllerType"), "{found:?}");
        }
    }
}

/// Another fault of the same block is judged beside it.
#[test]
fn crossed_output_limits_are_a_second_finding() {
    for class in CLASSES {
        let mut given = values("PD", Some(SMALLEST), None);
        given.push((Arc::from("yMin"), Value::Real(5.0)));
        let found = findings(class, given);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].message.contains("Td/Nd"), "{found:?}");
        assert!(found[1].message.contains("yMin <= yMax"), "{found:?}");
    }
}

/// As a rule of a class it would wait for a value of the wrong kind, as every rule about scalars does.
#[test]
fn the_rule_reads_scalars_alone() {
    let rule = ParamRule::RealQuotientGreaterOrEqual {
        dividend: "Td",
        divisor: "Nd",
        min: SMALLEST,
        mode: "controllerType",
        members: &["PD"],
    };
    let block = |values| BlockInstance {
        id: BlockId(0),
        class_iri: Arc::from(CLASSES[0]),
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: ParamTable { values },
        decl_order: 0,
        instance_iri: None,
    };
    let sound = block(values("PD", Some(1.0), Some(1.0)));
    assert!(!repeats_a_kind_finding(&sound, &[rule], rule));
    for name in ["Td", "Nd", "controllerType"] {
        let wrong = block(vec![(Arc::from(name), Value::Boolean(true))]);
        assert!(repeats_a_kind_finding(&wrong, &[rule], rule), "{name}");
    }
}
