//! A replaced value keeps the bits of both numbers, and its equality is total.

use super::ReplacedValue;
use crate::{DiagCode, Diagnostic};

#[test]
fn both_values_read_back_bit_for_bit_and_in_their_places() {
    let awkward = [
        -4.0,
        0.0,
        -0.0,
        0.0808,
        5e-324,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::from_bits(0x7ff8_0000_0000_1234),
    ];
    for given in awkward {
        for used in awkward {
            let value = ReplacedValue::new(given, used);
            assert_eq!(value.given().to_bits(), given.to_bits());
            assert_eq!(value.used().to_bits(), used.to_bits());
            assert_eq!(value, value, "equality is reflexive, also for a NaN");
            assert_eq!(
                value == ReplacedValue::new(used, given),
                given.to_bits() == used.to_bits(),
                "the two values are not interchangeable: {value:?}"
            );
        }
    }
}

#[test]
fn a_finding_differs_by_its_replaced_value_and_its_text_line_does_not() {
    let plain =
        Diagnostic::warning(DiagCode::ParameterOutOfRange, "short period").with_subject("b");
    assert_eq!(plain.replaced(), None);
    let with = |given, used| plain.clone().with_replaced(ReplacedValue::new(given, used));
    assert_eq!(with(-4.0, 0.0808), with(-4.0, 0.0808));
    assert_ne!(with(-4.0, 0.0808), plain);
    assert_ne!(with(-4.0, 0.0808), with(-3.0, 0.0808));
    assert_ne!(with(0.0, 0.0808), with(-0.0, 0.0808));
    assert_eq!(with(-4.0, 0.0808).to_string(), plain.to_string());
}

#[test]
fn the_debug_text_shows_numbers() {
    assert_eq!(
        format!("{:?}", ReplacedValue::new(-0.0, 2.5)),
        "ReplacedValue { given: -0.0, used: 2.5 }"
    );
}

#[test]
fn the_debug_text_of_a_finding_shows_replaced_values_only_where_it_has_them() {
    let plain = Diagnostic::warning(DiagCode::ParameterOutOfRange, "short").with_subject("b");
    let fields = "Diagnostic { severity: Warning, code: ParameterOutOfRange, message: \"short\", \
                  subject: Some(\"b\")";
    assert_eq!(format!("{plain:?}"), format!("{fields} }}"));
    assert_eq!(
        format!("{:?}", plain.with_replaced(ReplacedValue::new(1.0, 2.5))),
        format!("{fields}, replaced: ReplacedValue {{ given: 1.0, used: 2.5 }} }}")
    );
}
