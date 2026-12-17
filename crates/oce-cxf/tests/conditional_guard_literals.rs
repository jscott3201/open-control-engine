//! A conditional guard's literals and spellings at their edges (issue #1156): Integers and Reals
//! at the limits of their types, String literals with escapes, and the C-style `!` and `!=`
//! written against other tokens. Each case is decided both ways or refused through the importer,
//! on the composite of `guard_documents`.

use oce_diag::DiagCode;

use crate::guard_documents::*;
use Decision::{Kept, Pruned};

/// Assert each guard is refused with one `conditional-guard-unsupported` finding whose message
/// begins `prefix` and names `reason`.
fn assert_refused(guards: &[&str], prefix: &str, reason: &str) {
    for guard in guards {
        let refusal = refusal(guard);
        assert_eq!(refusal.len(), 1, "{guard}: {refusal:?}");
        assert_eq!(
            refusal[0].0,
            DiagCode::ConditionalGuardUnsupported,
            "{guard}"
        );
        assert!(
            refusal[0].1.starts_with(prefix) && refusal[0].1.contains(reason),
            "{guard}: {}",
            refusal[0].1
        );
    }
}

#[test]
fn signed_zeros_are_equal_and_neither_is_below_the_other() {
    // `==` with a Real operand is accepted beyond the CDL text pending an owner ruling.
    assert_decisions(&[
        ("-0.0 == 0.0", Kept),
        ("-0.0 < 0.0", Pruned),
        ("-0.0 >= 0", Kept),
        ("-(x * 0) == x * 0", Kept),
        ("abs(-0.0) <= 0", Kept),
    ]);
}

#[test]
fn an_integer_past_two_to_the_fifty_third_is_exact_against_an_integer_and_rounded_against_a_real() {
    // 2^53 + 1 has no f64. Against an Integer it compares exactly; in a relation with a Real it
    // is first converted to the nearest Real, 2^53, as Modelica converts the Integer operand of
    // a mixed relation; and `/` is a Real quotient, so it rounds there too.
    assert_decisions(&[
        ("9007199254740993 > 9007199254740992", Kept),
        ("9007199254740993 == 9007199254740992", Pruned),
        ("9007199254740993 > 9007199254740992.0", Pruned),
        ("9007199254740993 == 9007199254740992.0", Kept),
        ("9007199254740993 - 1 == 9007199254740992", Kept),
        ("9007199254740993 / 1 == 9007199254740992", Kept),
    ]);
}

#[test]
fn an_integer_is_exact_to_sixty_four_bits_and_an_overflow_is_refused() {
    assert_decisions(&[
        // Past the 32-bit range an Integer is still exact.
        ("2147483647 + 1 == 2147483648", Kept),
        ("-2147483648 - 1 < -2147483648", Kept),
        ("2147483647 * 2147483647 > 2147483647", Kept),
        // The 64-bit extremes, `i64::MIN` written as a literal and as a difference.
        ("9223372036854775807 > 9223372036854775806", Kept),
        ("-9223372036854775807 - 1 < -9223372036854775807", Kept),
        ("-9223372036854775808 == -9223372036854775807 - 1", Kept),
    ]);
    assert_refused(
        &[
            "9223372036854775807 + 1 > 0",
            "-9223372036854775807 - 2 < 0",
            "9223372036854775807 * 2 > 0",
            "-(-9223372036854775807 - 1) > 0",
            "abs(-9223372036854775807 - 1) > 0",
        ],
        "conditional guard failed to evaluate: ",
        "overflow",
    );
    // A literal past `i64` is refused while it is read.
    assert_refused(
        &["9223372036854775808 > 0", "x < 99999999999999999999"],
        "conditional guard did not parse: ",
        "out of range",
    );
}

#[test]
fn a_real_at_the_limits_of_its_type_decides_and_a_non_finite_one_is_refused() {
    assert_decisions(&[
        ("1.7976931348623157e308 > 1e308", Kept),
        ("4.9e-324 > 0", Kept),
        ("4.9e-324 / 2 > 0", Pruned),
        ("-1.7976931348623157e308 < -1e308", Kept),
    ]);
    assert_refused(
        &[
            "1.7976931348623157e308 * 2 > 0",
            "-1.7976931348623157e308 - 1e308 < 0",
            "x / 0 > 0",
        ],
        "conditional guard failed to evaluate: ",
        "non-finite",
    );
}

#[test]
fn string_escapes_are_read_as_the_lexer_reads_them_today() {
    // String `==` and `<>` are accepted beyond the CDL text pending an owner ruling. `\"`, `\\`,
    // `\n` and `\t` are read as Modelica reads them. Any other escape keeps the character after
    // the backslash, so `\r` reads as `r` and the invalid `\q` as `q`, where Modelica reads `\r`
    // as a carriage return and has no `\q`: issue #1185 tracks that, and the last two cases
    // pin today's reading, not the intended one.
    assert_decisions(&[
        (r#""a\"b" <> "a\\b""#, Kept),
        (r#""\\" == "\\""#, Kept),
        (r#""a\nb" <> "anb""#, Kept),
        (r#""a\tb" <> "atb""#, Kept),
        // An escaped quote does not end the literal, so the `!` after it is text.
        (r#""\"!" == "\"!""#, Kept),
        (r#""\"!" == "\"not ""#, Pruned),
        (r#""a\rb" == "arb""#, Kept),
        (r#""a\qb" == "aqb""#, Kept),
    ]);
    assert_refused(&[r#""a\" == "a""#], "conditional guard did not parse: ", "");
}

#[test]
fn the_c_style_negation_is_read_wherever_it_is_written() {
    // `!` against a keyword or a name and before a parenthesis; `!=` with no spaces.
    assert_decisions(&[
        ("a and!b", Kept),
        ("b or!a", Pruned),
        ("!(!a)", Kept),
        ("!(n!=2)", Kept),
        ("n!=3", Kept),
    ]);
    // Modelica takes one `not` before a relation, so a doubled negation needs parentheses,
    // however it is spelt.
    assert_refused(
        &["not!b", "!!a", "a and !!b", "not not a"],
        "conditional guard did not parse: ",
        "not",
    );
}

#[test]
fn a_guard_is_decided_alike_on_every_load_and_in_every_spelling_of_its_operators() {
    // `!`/`not` and `!=`/`<>` are one guard, and the decision does not move between loads.
    let spellings = [
        "!(n != 2) and !b",
        "not (n <> 2) and not b",
        "not(n<>2)and not b",
        "\tnot\n(n <> 2)\r\nand not b ",
    ];
    for guard in spellings {
        for _ in 0..3 {
            assert_eq!(decided(guard), Kept, "{guard:?}");
        }
    }
}
