use super::{FIRST_NOT_PLAIN, SMALLEST_PLAIN, number_text};

/// Each number with its text, which also reads back to the same bits.
fn assert_written(rows: &[(f64, &str)]) {
    for &(value, text) in rows {
        assert_eq!(number_text(value), text, "{value:e}");
        let read: f64 = text.parse().expect("a number");
        assert_eq!(read.to_bits(), value.to_bits(), "{text}");
    }
}

#[test]
fn a_limit_or_a_value_is_written_short_and_reads_back_bit_for_bit() {
    assert_written(&[
        (1e-37, "1e-37"),
        (1e-13, "1e-13"),
        (1e-10, "1e-10"),
        (0.001, "0.001"),
        (1.0, "1"),
        (1e12, "1000000000000"),
        (f64::MAX, "1.7976931348623157e308"),
        // Seventeen digits, in plain digits and in the exponent form.
        (0.1 + 0.2, "0.30000000000000004"),
        (2.2250738585072014e-308, "2.2250738585072014e-308"),
    ]);
}

#[test]
fn the_form_changes_at_the_two_ends_of_the_usual_range() {
    assert_written(&[
        (SMALLEST_PLAIN, "0.0001"),
        (SMALLEST_PLAIN.next_down(), "9.999999999999999e-5"),
        (FIRST_NOT_PLAIN.next_down(), "9999999999999998"),
        (FIRST_NOT_PLAIN, "1e16"),
        (-SMALLEST_PLAIN, "-0.0001"),
        (-FIRST_NOT_PLAIN, "-1e16"),
        // The largest Integer that a Real parameter takes.
        (9_007_199_254_740_992.0, "9007199254740992"),
    ]);
}

/// A finding can hold each of these: a model can give the finite ones, and a finding about a value that is
/// not finite names an infinity or `NaN`.
#[test]
fn a_zero_a_subnormal_a_negative_and_an_infinite_value_read_back_too() {
    assert_written(&[
        (0.0, "0"),
        (-0.0, "-0"),
        (5e-324, "5e-324"),
        (-5e-324, "-5e-324"),
        (f64::MIN_POSITIVE.next_down(), "2.225073858507201e-308"),
        (-1.0, "-1"),
        (-1e-37, "-1e-37"),
        (f64::MIN, "-1.7976931348623157e308"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ]);
    for nan in [f64::NAN, -f64::NAN, f64::from_bits(0x7ff0_0000_0000_0001)] {
        assert_eq!(number_text(nan), "NaN");
    }
}

/// Bit patterns over the whole range, both signs, and each power of ten with its neighbours: the text
/// reads back, is never longer than 24 characters, and is what the catalog writes apart from `.0`.
#[test]
fn every_text_reads_back_and_is_short_and_is_the_form_of_the_catalog() {
    let powers = (-323..=308).map(|exponent| format!("1e{exponent}").parse().expect("a power"));
    let near = powers.flat_map(|power: f64| [power.next_down(), power, power.next_up()]);
    let mut bits = 0x9e37_79b9_7f4a_7c15_u64;
    let spread = (0..20_000).map(|_| {
        bits ^= bits << 13;
        bits ^= bits >> 7;
        bits ^= bits << 17;
        f64::from_bits(bits)
    });
    for value in near.chain(spread).filter(|value| value.is_finite()) {
        for value in [value, -value] {
            let text = number_text(value);
            let read: f64 = text.parse().expect("a number");
            assert_eq!(read.to_bits(), value.to_bits(), "{text}");
            assert!(text.len() <= 24, "{text}");
            let catalog = format!("{value:?}");
            assert_eq!(text, catalog.strip_suffix(".0").unwrap_or(&catalog));
        }
    }
}
