//! Unit tests of the guard language's source preparation and refusal list
//! ([`super::guard_expressions`]). Whole guards are decided through the importer in
//! `tests/conditional_guard_expressions.rs`.

use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_expr::{ExprAst, UnOp};

use super::ResolverDiagnostics;
use super::guard_expressions::{normalize_guard_expr, unknown_param};

#[test]
fn guard_pays_for_source_before_normalization() {
    oce_expr::with_eval_budget(2, || {
        let ast = crate::ground::parse_prepared("!x", normalize_guard_expr).unwrap();
        assert!(matches!(ast, ExprAst::Unary(UnOp::Not, _)));
        assert_eq!(oce_expr::eval_fuel_remaining(), Some(0));
        assert!(matches!(
            crate::ground::parse_prepared("!x", |_| -> String { panic!("unpaid normalization") }),
            Err(oce_expr::ExprError::ExpressionTooExpensive { limit: 2 })
        ));
    });
}

#[test]
fn the_c_style_negation_and_inequality_are_spelled_as_modelica_outside_strings() {
    for (written, read) in [
        ("!have", "not have"),
        ("!(a and b)", "not (a and b)"),
        ("a != b", "a <> b"),
        ("!a != !b", "not a <> not b"),
        ("a <> b", "a <> b"),
        ("not a", "not a"),
        ("!!a", "not not a"),
        // A word written against the `!` is kept apart from `not`.
        ("a and!b", "a and not b"),
        ("not!b", "not not b"),
        ("x_1!b", "x_1 not b"),
        ("(!a)", "(not a)"),
        ("1!a", "1 not a"),
        // Spellings that read as `anot and b` and `anot <b` before, decided when the owner
        // declared `anot`, now keep the `not` apart and do not parse.
        ("a!and b", "a not and b"),
        ("a!<b", "a not <b"),
    ] {
        assert_eq!(normalize_guard_expr(written), read, "{written}");
    }
}

#[test]
fn a_negation_inside_a_string_literal_is_text() {
    // A String literal is still lexed (its comparison is refused by evaluation, issue #1186),
    // so the `!` inside the literal is not respelled: the refusal names what was written.
    for (written, read) in [
        (r#""!" == "not ""#, r#""!" == "not ""#),
        (r#"s != "a!=b""#, r#"s <> "a!=b""#),
        // An escaped quote does not end the literal; the `!` after it is still text.
        (r#""a\"!" == s"#, r#""a\"!" == s"#),
        // An escaped backslash does end its escape; the quote after it closes the literal.
        (r#""a\\" == s and !t"#, r#""a\\" == s and not t"#),
        // An unterminated literal is copied as written; the parser refuses it.
        (r#""!a"#, r#""!a"#),
        // A backslash at the very end is copied too.
        ("\"a\\", "\"a\\"),
    ] {
        assert_eq!(normalize_guard_expr(written), read, "{written}");
    }
}

#[test]
fn unknown_guard_parameters_close_on_the_first_displayed_finding_that_does_not_fit() {
    let owner: Arc<str> = Arc::from("x".repeat(256 * 1024));
    let shown = format!("{}…", "x".repeat(509));
    let message = "conditional guard references unknown parameter `unknownFlag`";
    let mut diagnostics = ResolverDiagnostics::new();
    let room = message.len() + shown.len();
    diagnostics.push(Diagnostic::error(
        DiagCode::MalformedDocument,
        " ".repeat(oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES - room),
    ));
    for _ in 0..3 {
        unknown_param(&owner, "unknownFlag", &mut diagnostics);
    }
    assert_eq!(diagnostics.len(), 3);
    assert_eq!(
        diagnostics[1],
        Diagnostic::error(DiagCode::ConditionalGuardUnknownParameter, message)
            .with_subject(shown.clone())
    );
    assert_eq!(
        diagnostics[2],
        Diagnostic::error(
            DiagCode::ResourceLimitExceeded,
            format!(
                "2 more diagnostic(s) are not listed, the first of them `conditional-guard-unknown-parameter` on `{shown}`: a diagnostic list holds at most 8388608 bytes of message and subject text"
            )
        )
    );
}
