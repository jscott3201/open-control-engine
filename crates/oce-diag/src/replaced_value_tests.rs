//! A replaced value keeps the bits of both numbers, and its equality is total.

use super::ReplacedValue;
use crate::{DiagCode, Diagnostic, Severity};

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

/// A finding without the replaced value, with the derived `Debug`: what the hand-written one must
/// print for a finding that has none.
mod derived {
    use std::sync::Arc;

    use crate::{DiagCode, Severity};

    #[derive(Debug)]
    #[expect(dead_code, reason = "the fields are read by the derived `Debug` only")]
    pub struct Diagnostic {
        pub severity: Severity,
        pub code: DiagCode,
        pub message: String,
        pub subject: Option<Arc<str>>,
    }
}

#[test]
fn the_debug_text_of_a_finding_without_replaced_values_is_the_derived_one() {
    let texts = [
        "",
        "short",
        "two\nlines\tand \"quotes\" \\ {braces} {{}}",
        "nul \0, bell \x07, delete \x7f",
        "\u{202e}right to left\u{200b}\u{feff}, e\u{301}, \u{1f321}",
        "Diagnostic { replaced: None }",
    ];
    let subjects = texts.map(Some).into_iter().chain([None]);
    let subjects: Vec<Option<&str>> = subjects.collect();
    for severity in [Severity::Error, Severity::Warning, Severity::Info] {
        for &code in crate::tests::PINNED_CODES {
            for message in texts {
                for &subject in &subjects {
                    let mut finding = Diagnostic::new(severity, code, message);
                    finding.subject = subject.map(Into::into);
                    let derived = derived::Diagnostic {
                        severity,
                        code,
                        message: message.to_owned(),
                        subject: subject.map(Into::into),
                    };
                    assert_eq!(format!("{finding:?}"), format!("{derived:?}"));
                    assert_eq!(format!("{finding:#?}"), format!("{derived:#?}"));
                    let (finding, derived) = (Some(vec![(1, finding)]), Some(vec![(1, derived)]));
                    assert_eq!(format!("{finding:?}"), format!("{derived:?}"));
                    assert_eq!(format!("{finding:#?}"), format!("{derived:#?}"));
                }
            }
        }
    }
}

#[test]
fn the_debug_text_of_a_finding_with_replaced_values_ends_with_them() {
    let finding = Diagnostic::warning(DiagCode::ParameterOutOfRange, "short")
        .with_subject("b")
        .with_replaced(ReplacedValue::new(1.0, 2.5));
    assert_eq!(
        format!("{finding:?}"),
        "Diagnostic { severity: Warning, code: ParameterOutOfRange, message: \"short\", \
         subject: Some(\"b\"), replaced: ReplacedValue { given: 1.0, used: 2.5 } }"
    );
}
