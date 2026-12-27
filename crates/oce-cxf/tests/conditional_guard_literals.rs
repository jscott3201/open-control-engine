//! A conditional guard's literals and spellings at their edges (issue #1156): Integers and Reals
//! at the limits of their types, String literals with escapes, and the C-style `!` and `!=`
//! written against other tokens. Each case is decided both ways or refused through the importer,
//! on the composite of `guard_documents`. `==` and `<>` compare two Integers (or two values of
//! one enumeration type) and are refused with a Real or a String operand (issue #1186), at these
//! edges as anywhere.

use oce_cxf::CxfError;
use oce_diag::DiagCode;
use serde_json::json;

use crate::guard_documents::*;
use Decision::{Kept, Pruned};

/// Assert each guard is refused with one `conditional-guard-unsupported` finding whose message
/// begins `prefix` and names `reason` after it.
fn assert_refused(guards: &[&str], prefix: &str, reason: &str) {
    assert!(!reason.is_empty(), "a reason that cannot fail to match");
    for guard in guards {
        let refusal = refusal(guard);
        assert_eq!(refusal.len(), 1, "{guard}: {refusal:?}");
        assert_eq!(
            refusal[0].0,
            DiagCode::ConditionalGuardUnsupported,
            "{guard}"
        );
        assert!(
            refusal[0]
                .1
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.contains(reason)),
            "{guard}: {}",
            refusal[0].1
        );
    }
}

#[test]
fn signed_zeros_order_as_equal_and_their_equality_is_refused() {
    assert_decisions(&[
        ("-0.0 < 0.0", Pruned),
        ("-0.0 >= 0", Kept),
        ("-0.0 >= 0.0 and -0.0 <= 0.0", Kept),
        ("-(x * 0) >= x * 0 and -(x * 0) <= x * 0", Kept),
        ("abs(-0.0) <= 0", Kept),
    ]);
    // Decided `Kept` before issue #1186: a signed zero is a Real like any other.
    for (guard, op, right) in [
        ("-0.0 == 0.0", "==", "Real"),
        ("0.0 <> -0.0", "<>", "Real"),
        ("-(x * 0) == x * 0", "==", "Real"),
        ("-0.0 == 0", "==", "Integer"),
    ] {
        assert_eq!(
            refusal(guard),
            equality_refusal(op, "Real", right),
            "{guard}"
        );
    }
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
        ("9007199254740993 >= 9007199254740992.0", Kept),
        ("9007199254740993 <= 9007199254740992.0", Kept),
        ("9007199254740993 - 1 == 9007199254740992", Kept),
        ("9007199254740993 / 1 <= 9007199254740992", Kept),
        ("9007199254740993 / 1 > 9007199254740992", Pruned),
    ]);
    // Decided `Kept` before issue #1186, by the rounding above: an equality with a Real on
    // either side is refused, and `/` makes its Integer operands a Real.
    assert_eq!(
        refusal("9007199254740993 == 9007199254740992.0"),
        equality_refusal("==", "Integer", "Real")
    );
    assert_eq!(
        refusal("9007199254740993 / 1 == 9007199254740992"),
        equality_refusal("==", "Real", "Integer")
    );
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
    // An equality at the limits is refused as a Real comparison when both operands are finite,
    // and as the non-finite operand when one is not: that operand is refused where it is
    // produced, before `==` reads it.
    for guard in [
        "1.7976931348623157e308 == 1.7976931348623157e308",
        "4.9e-324 <> 0.0",
        "inf == Modelica.Constants.inf",
    ] {
        let op = if guard.contains("==") { "==" } else { "<>" };
        assert_eq!(
            refusal(guard),
            equality_refusal(op, "Real", "Real"),
            "{guard}"
        );
    }
    assert_refused(
        &[
            "x / 0 == x / 0",
            "0.0 / 0 <> 0.0 / 0",
            "0.0 / 0 == 1.0",
            "1.0 == 1e400",
            "-x / 0 == x / 0",
        ],
        "conditional guard failed to evaluate: ",
        "non-finite",
    );
}

#[test]
fn a_string_with_escapes_is_lexed_whole_and_its_comparison_is_refused() {
    // Each of these decided before issue #1186, by the lexer's reading of the escapes. A String
    // comparison is now refused, so a guard can no longer show what an escape was read as: the
    // values are pinned in `oce-expr` (`eval_equality_tests`), where issue #1185 tracks that
    // `\r` reads as `r` and the invalid `\q` as `q`. What a guard still shows is that each
    // literal is lexed whole: both operands reach the comparison, where a literal ended early
    // by an escaped quote would not parse.
    for (guard, op) in [
        (r#""a\"b" <> "a\\b""#, "<>"),
        (r#""\\" == "\\""#, "=="),
        (r#""a\nb" <> "anb""#, "<>"),
        (r#""a\tb" <> "atb""#, "<>"),
        // An escaped quote does not end the literal, so the `!` after it is text.
        (r#""\"!" == "\"!""#, "=="),
        (r#""\"!" == "\"not ""#, "=="),
        (r#""a\rb" == "arb""#, "=="),
        (r#""a\qb" == "aqb""#, "=="),
    ] {
        assert_eq!(
            refusal(guard),
            equality_refusal(op, "String", "String"),
            "{guard}"
        );
    }
    assert_refused(
        &[r#""a\" == "a""#],
        "conditional guard did not parse: ",
        "unterminated string literal",
    );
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
        "operator 'not' has no left operand",
    );
}

#[test]
fn a_negation_written_against_a_name_no_longer_joins_it() {
    // Before the first fix round of GitHub #1182 a `!` after a word was respelt `not ` with no
    // space before it, so `a!and b` read as `anot and b` and `n!<3` as `nnot <3`, decided when
    // the owner declares `anot` or `nnot`. The `!` is now a separate `not`, and those spellings
    // do not parse.
    let mut declared = literal_declarations();
    declared.push(("anot", "S231:Boolean".to_owned(), json!(true)));
    declared.push(("nnot", "S231:Integer".to_owned(), json!(1)));
    // The old readings are decided over these declarations.
    for (guard, blocks) in [("anot and b", 1), ("nnot < 3", 2)] {
        let graph = import(&guarded_over(declared.clone(), guard)).expect(guard);
        assert_eq!(graph.blocks.len(), blocks, "{guard}");
    }
    for guard in ["a!and b", "a!<b", "n!<3"] {
        let Err(CxfError::Validation {
            diagnostics: refusal,
            ..
        }) = import(&guarded_over(declared.clone(), guard))
        else {
            panic!("{guard}: expected a refusal");
        };
        assert_eq!(refusal.len(), 1, "{guard}: {refusal:?}");
        assert_eq!(
            refusal[0].code,
            DiagCode::ConditionalGuardUnsupported,
            "{guard}"
        );
        assert!(
            refusal[0]
                .message
                .starts_with("conditional guard did not parse: "),
            "{guard}: {}",
            refusal[0].message
        );
    }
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
