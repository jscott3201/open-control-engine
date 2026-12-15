//! Ground-mode value grounding (doc 04 §8): turn a parsed
//! [`CxfValue`] parameter/constant binding into a ground [`oce_model::Value`].
//!
//! Three input shapes (verified against `dto::CxfValue`):
//! - bare JSON literals (`Bool`/`Int`/`Float`) ground **literal-natural** to the matching `Value`
//!   variant. A bare `Int` feeding a Real-typed parameter is *not* re-typed here: the resolver
//!   holds each grounded binding in its parameter's type right after this, before anything reads
//!   it (`resolve::real_parameters`, issues #683, #735).
//! - typed XSD literals (`{"@value","@type"}`) parse the lexical form per the datatype, read only
//!   as an exact XML Schema IRI (`http://www.w3.org/2001/XMLSchema#double`, issue #612).
//! - `Expr(string)` is parsed under the document budget and evaluated against a [`Scope`] of the
//!   already-ground parameters visible to the binding. For a leaf *member* binding that is
//!   Step 7's incremental [`crate::scope_chain::ParamScope`] — the enclosing scope chain plus
//!   earlier-declared sibling members, enclosing-first for values. A composite's *own*
//!   declaration chain instead grounds as one mutual, order-independent scope in the
//!   resolver's declaration-scope mechanism (issue #240), which supplies its own `Scope` impl
//!   and hands the finished entries onward.
//!
//! Every failure path, including over-limit expression depth or size, is a typed [`GroundErr`] —
//! **never a panic, never an `unwrap`** on input-derived text. The resolver maps a `GroundErr` to a
//! [`oce_diag::DiagCode::GroundingFailed`] diagnostic, except [`GroundErr::NonFinite`], which
//! [`ground_param_value`] raises for a non-finite parameter value or expression intermediate and
//! which maps to [`oce_diag::DiagCode::NonFiniteParameter`] (issue #362).

use std::fmt;

use oce_diag::Diagnostic;

use oce_expr::{EvalResult, Scope};
use oce_model::{Value, g36_integer_constant};

use crate::dto::CxfValue;

/// Parse an expression with the reader's field limits before a parse error renders a token.
pub(crate) fn parse_expression(text: &str) -> Result<oce_expr::ExprAst, oce_expr::ExprError> {
    parse_prepared(text, |source| source)
}

/// Charge the written UTF-8 source before even preparing it (guards expand `!` to `not `).
/// This is outside the evaluator's own per-call frame.
pub(crate) fn parse_prepared<'a, T: AsRef<str>>(
    text: &'a str,
    prepare: impl FnOnce(&'a str) -> T,
) -> Result<oce_expr::ExprAst, oce_expr::ExprError> {
    oce_expr::spend_eval_fuel(text.len() as u64)?;
    oce_expr::parse_with_excerpts(
        prepare(text).as_ref(),
        oce_diag::identifier_excerpt,
        oce_diag::reader_text_excerpt,
    )
    .map_err(display_expression_error)
}

fn display_expression_error(error: oce_expr::ExprError) -> oce_expr::ExprError {
    use oce_expr::ExprError;
    match error {
        ExprError::UnknownIdent(name) => {
            ExprError::UnknownIdent(oce_diag::quoted_identifier(&name))
        }
        ExprError::UnsupportedFunction(name) => {
            ExprError::UnsupportedFunction(oce_diag::quoted_identifier(&name))
        }
        ExprError::NonCanonicalEnumeration {
            written,
            canonical,
            member,
        } => ExprError::NonCanonicalEnumeration {
            written: oce_diag::quoted_identifier(&written),
            canonical,
            member: oce_expr::expected_member(canonical, &member).to_owned(),
        },
        other => other,
    }
}

pub(crate) fn evaluate_finite(
    text: &str,
    scope: &dyn Scope,
) -> Result<EvalResult, oce_expr::ExprError> {
    evaluate_parsed_finite(&parse_expression(text)?, scope)
}

pub(crate) fn evaluate_parsed_finite(
    ast: &oce_expr::ExprAst,
    scope: &dyn Scope,
) -> Result<EvalResult, oce_expr::ExprError> {
    oce_expr::eval_finite(ast, scope).map_err(display_expression_error)
}

fn evaluate_parsed(
    ast: &oce_expr::ExprAst,
    scope: &dyn Scope,
) -> Result<EvalResult, oce_expr::ExprError> {
    oce_expr::eval(ast, scope).map_err(display_expression_error)
}

/// A typed grounding failure (mapped by the resolver to `GroundingFailed`). Never panics.
#[derive(Clone, Debug)]
pub(crate) enum GroundErr {
    /// A typed literal's lexical form did not parse as its datatype (e.g. `i64` overflow, NaN-garbage).
    BadLiteral {
        /// The XSD datatype IRI as written.
        datatype: String,
        /// The lexical `@value` that failed to parse.
        lexical: String,
        /// The Rust type we tried to parse into (`"Real"`/`"Integer"`/`"Boolean"`).
        want: &'static str,
    },
    /// The `@type` datatype was not an XML Schema datatype this engine reads, written in full
    /// (issue #612). Holds the displayed datatype identifier.
    UnknownDatatype(String),
    /// An `Expr` binding failed to evaluate to a ground value (unbound symbol, type error, …).
    Expr(oce_expr::ExprError),
    /// The source charge failed before parsing. A nested budget can report the same
    /// numeric limit as an evaluation, so guard scopes need the origin of the refusal.
    ParseBudget(oce_expr::ExprError),
    /// The binding did not ground to a scalar — an `Expr` that evaluated to an array (legal only
    /// on an `isArray` parameter, which the resolver expands in `arrays.rs` before reaching here)
    /// or a `List` (array) value on a non-array parameter node.
    NonScalar,
    /// An array parameter's value did not fit its declared shape (element count, dimensionality,
    /// or a non-array result); the message is reported verbatim.
    ArrayShape(String),
    /// A parameter binding grounded to, or passed through, a non-finite Real (`NaN`, `+inf`,
    /// `-inf`): a non-finite literal, or any non-finite expression intermediate under the
    /// strict-finite evaluator (issue #362). Raised only by [`ground_param_value`]; mapped to
    /// [`oce_diag::DiagCode::NonFiniteParameter`] by [`GroundErr::diag_code`].
    NonFinite {
        /// The offending value, rendered (`NaN`, `inf` or `-inf`).
        value: &'static str,
        /// `true` when the value was an expression intermediate rather than the final value.
        intermediate: bool,
    },
}

impl GroundErr {
    /// The diagnostic code a resolver site reports this failure under: `non-finite-parameter`
    /// for [`GroundErr::NonFinite`], `grounding-failed` for everything else.
    pub(crate) fn diag_code(&self) -> oce_diag::DiagCode {
        match self {
            GroundErr::NonFinite { .. } => oce_diag::DiagCode::NonFiniteParameter,
            GroundErr::Expr(oce_expr::ExprError::NonCanonicalEnumeration { .. }) => {
                oce_diag::DiagCode::UnknownEnumType
            }
            _ => oce_diag::DiagCode::GroundingFailed,
        }
    }
}

impl fmt::Display for GroundErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GroundErr::BadLiteral {
                datatype,
                lexical,
                want,
            } => write!(
                f,
                "typed literal {lexical:?} (datatype {datatype}) is not a valid {want}"
            ),
            GroundErr::UnknownDatatype(dt) => write!(
                f,
                "typed literal datatype `{}` is not an XML Schema datatype the engine reads; write \
                 it in full as `{XSD}` followed by `double`, `float`, `decimal`, `integer`, `int`, \
                 `long` or `boolean`",
                dt
            ),
            GroundErr::Expr(oce_expr::ExprError::NonCanonicalEnumeration {
                written,
                canonical,
                member,
            }) => write!(
                f,
                "enumeration `{written}` is not written under its canonical class path; write `{canonical}.{member}`"
            ),
            GroundErr::Expr(e) | GroundErr::ParseBudget(e) => {
                write!(f, "expression binding did not ground: {e}")
            }
            GroundErr::NonScalar => f.write_str("binding did not ground to a scalar value"),
            GroundErr::ArrayShape(message) => f.write_str(message),
            GroundErr::NonFinite {
                value,
                intermediate: false,
            } => write!(f, "must be finite; got {value}"),
            GroundErr::NonFinite {
                value,
                intermediate: true,
            } => write!(
                f,
                "must be finite; its expression produced a non-finite intermediate ({value})"
            ),
        }
    }
}

/// The refusal of an enumeration written under a path other than its canonical class path
/// (issue #762): the written path quoted through [`oce_diag::quoted_identifier`],
/// and the spelling expected, `expected` (engine text: the canonical path, with `.<member>` for a
/// value). Shared by every site that refuses one: a grounded value, a conditional guard's literal
/// and a typing IRI.
pub(crate) fn non_canonical_enumeration_message(written: &str, expected: &str) -> String {
    format!(
        "enumeration `{}` is not written under its canonical class path; write `{expected}`",
        oce_diag::quoted_identifier(written)
    )
}

/// The XML Schema namespace, the one namespace a typed literal's datatype is read in.
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// The name of an XML Schema datatype written in full (`http://www.w3.org/2001/XMLSchema#double`
/// → `double`), or `None` for any other spelling (issue #612, owner ruling of 2026-12-01). Until
/// that issue the datatype was read by its fragment after the last `#` or `/`, so
/// `http://example.org#double`, `urn:x/double` and `xsd:foo/double` were read as `double` and
/// `http://evil.example/integer` grounded `7` as an Integer. The names read are the authoring
/// importer's (`oce-author`'s `import::values`), so the two readers agree. Total; never panics.
pub(crate) fn literal_kind(datatype: &str) -> Option<LiteralKind> {
    match datatype.strip_prefix(XSD)? {
        "double" | "float" | "decimal" => Some(LiteralKind::Real),
        "integer" | "int" | "long" => Some(LiteralKind::Integer),
        "boolean" => Some(LiteralKind::Boolean),
        "string" => Some(LiteralKind::Text),
        _ => None,
    }
}

/// The closed XML Schema set shared by field validation and numeric grounding.
pub(crate) enum LiteralKind {
    Real,
    Integer,
    Boolean,
    Text,
}

/// Ground one [`CxfValue`] to an [`oce_model::Value`] against `scope` (only `Expr` consults it).
///
/// # Errors
/// Returns a [`GroundErr`] on any parse / evaluation failure — never panics.
pub(crate) fn ground_value(value: &CxfValue, scope: &dyn Scope) -> Result<Value, GroundErr> {
    ground_with(value, scope, evaluate_parsed)
}

/// Ground a **parameter** binding under the engine-wide finiteness rule (issue #362).
///
/// Identical to [`ground_value`] except that an `Expr` is evaluated strict-finite
/// ([`oce_expr::eval_str_finite`] — no node may produce `NaN`/`±inf`, so `integer(1/0)`,
/// `sign(0/0)`, `min(1/0, 3)` or `p > 0` over a non-finite `p` cannot absorb one), and a grounded
/// non-finite Real literal is refused. Every resolver site that grounds a declared parameter —
/// leaf members, composite and root declarations, array elements — uses this entry; connector
/// attribute bounds keep [`ground_value`].
///
/// # Errors
/// Every [`ground_value`] error, plus [`GroundErr::NonFinite`]. Never panics.
pub(crate) fn ground_param_value(value: &CxfValue, scope: &dyn Scope) -> Result<Value, GroundErr> {
    match ground_with(value, scope, evaluate_parsed_finite) {
        Ok(Value::Real(v)) if !v.is_finite() => Err(GroundErr::NonFinite {
            value: non_finite_name(v),
            intermediate: false,
        }),
        Err(GroundErr::Expr(error)) => Err(expr_failure(error)),
        other => other,
    }
}

/// The diagnostic for a declared parameter that failed to ground.
///
/// A non-finite value or intermediate (issue #362) reports `non-finite-parameter` with the
/// **declaring instance** (`owner`) as subject and the parameter named in the message; every other
/// failure keeps `grounding-failed` on the parameter node, as before.
#[cfg(test)]
pub(crate) fn ground_failure(error: &GroundErr, parameter_iri: &str, owner: &str) -> Diagnostic {
    let (finding, subject) = grounding_finding(error, parameter_iri, owner);
    finding.with_subject(subject)
}

/// Leave the subject borrowed so an array can share it across its elements' findings.
pub(crate) fn grounding_finding<'a>(
    error: &GroundErr,
    parameter_iri: &'a str,
    owner: &'a str,
) -> (Diagnostic, &'a str) {
    match error {
        GroundErr::NonFinite { .. } => (
            Diagnostic::error(
                error.diag_code(),
                format!(
                    "parameter `{}` on `{}` {error}",
                    oce_diag::quoted_identifier(crate::resolve::local_name(parameter_iri)),
                    oce_diag::quoted_identifier(owner)
                ),
            ),
            owner,
        ),
        _ => (
            Diagnostic::error(error.diag_code(), error.to_string()),
            parameter_iri,
        ),
    }
}

/// Re-type a strict-evaluation [`oce_expr::ExprError::NonFinite`] as an intermediate
/// [`GroundErr::NonFinite`]; every other expression error stays [`GroundErr::Expr`].
pub(crate) fn expr_failure(error: oce_expr::ExprError) -> GroundErr {
    match error {
        oce_expr::ExprError::NonFinite { value } => GroundErr::NonFinite {
            value,
            intermediate: true,
        },
        other => GroundErr::Expr(other),
    }
}

fn non_finite_name(v: f64) -> &'static str {
    if v.is_nan() {
        "NaN"
    } else if v > 0.0 {
        "inf"
    } else {
        "-inf"
    }
}

type ExprEval = fn(&oce_expr::ExprAst, &dyn Scope) -> Result<EvalResult, oce_expr::ExprError>;

// The catalog test below pins this fast path. Its reverse search for '.' must not scan
// arbitrary source before the budget check, even after the document has run out of fuel.
const CONSTANT_PATH_BYTES: usize = 128;

pub(crate) fn parse_binding(text: &str) -> Result<oce_expr::ExprAst, GroundErr> {
    parse_expression(text).map_err(|error| match error {
        oce_expr::ExprError::ExpressionTooExpensive { .. } => GroundErr::ParseBudget(error),
        _ => GroundErr::Expr(error),
    })
}

fn ground_with(value: &CxfValue, scope: &dyn Scope, eval: ExprEval) -> Result<Value, GroundErr> {
    match value {
        CxfValue::Bool(b) => Ok(Value::Boolean(*b)),
        CxfValue::Int(i) => Ok(Value::Integer(*i)),
        CxfValue::Float(f) => Ok(Value::Real(*f)),
        CxfValue::Typed(typed) => ground_typed(&typed.value, &typed.datatype),
        CxfValue::Expr(text) => {
            if text.len() <= CONSTANT_PATH_BYTES
                && let Some(value) = g36_integer_constant(text)
            {
                return Ok(Value::Integer(value));
            }
            let ast = parse_binding(text)?;
            match eval(&ast, scope) {
                // `EvalResult` is `#[non_exhaustive]`; the wildcard rejects every non-scalar
                // result — today an `Array` on a scalar parameter (array parameters never reach
                // this: the resolver expands them in `arrays.rs` first).
                Ok(EvalResult::Scalar(v)) => Ok(v),
                Ok(_) => Err(GroundErr::NonScalar),
                Err(e) => Err(GroundErr::Expr(e)),
            }
        }
        // A `List` is an array value. The resolver decodes an array-parameter's `List` per-element
        // BEFORE calling this — so a `List` reaching here is an array value on a
        // non-array (scalar) parameter node: a malformed binding, reported as a typed failure.
        CxfValue::List(_) => Err(GroundErr::NonScalar),
    }
}

#[test]
fn constant_paths_fit_the_bounded_pre_parse_probe() {
    for class in oce_model::enumeration_classes() {
        for member in class.members {
            assert!(class.qualified_path.len() + 1 + member.len() <= CONSTANT_PATH_BYTES);
        }
    }
}

/// Parse a typed XSD literal `{@value, @type}` to a `Value` by its datatype, an exact XML Schema
/// IRI ([`literal_kind`]); any other datatype is [`GroundErr::UnknownDatatype`], quoted as an excerpt.
fn ground_typed(lexical: &str, datatype: &str) -> Result<Value, GroundErr> {
    let bad = |want: &'static str| GroundErr::BadLiteral {
        datatype: datatype.to_owned(),
        lexical: oce_diag::reader_text_excerpt(lexical).into_owned(),
        want,
    };
    match literal_kind(datatype) {
        // `double`/`float`/`decimal` → Real. `f64::from_str` faithfully accepts `inf`/`nan` (and
        // signed forms); `ground_value` grounds them as-is (a faithful lowering, still used for
        // connector attribute bounds). Parameter sites use `ground_param_value`, which refuses
        // them and every non-finite expression intermediate (issue #362) — see tests below.
        Some(LiteralKind::Real) => lexical
            .parse::<f64>()
            .map(Value::Real)
            .map_err(|_| bad("Real")),
        // `integer`/`int`/`long` → Integer. Out-of-`i64` lexicals (overflow) are a typed error,
        // NOT a panic (hit the type-domain boundary on purpose).
        Some(LiteralKind::Integer) => lexical
            .parse::<i64>()
            .map(Value::Integer)
            .map_err(|_| bad("Integer")),
        Some(LiteralKind::Boolean) => lexical
            .parse::<bool>()
            .map(Value::Boolean)
            .map_err(|_| bad("Boolean")),
        _ => Err(GroundErr::UnknownDatatype(oce_diag::quoted_identifier(
            datatype,
        ))),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oce_model::EnumClassId;

    use super::*;
    use crate::scope_chain::{IndexedEntries, ParamScope, ScopeFrame};

    /// An empty scope for grounding literals (which never consult it).
    fn no_scope() -> ParamScope<'static> {
        ParamScope::empty()
    }

    #[test]
    fn bare_literals_ground_literal_natural() {
        assert!(
            ground_value(&CxfValue::Bool(true), &no_scope())
                .unwrap()
                .bit_eq(&Value::Boolean(true))
        );
        assert!(
            ground_value(&CxfValue::Int(42), &no_scope())
                .unwrap()
                .bit_eq(&Value::Integer(42))
        );
        assert!(
            ground_value(&CxfValue::Float(1.5), &no_scope())
                .unwrap()
                .bit_eq(&Value::Real(1.5))
        );
        // The minimal_loop del.y_start case: a bare Int grounds to Integer, NOT re-typed to Real.
        assert!(
            ground_value(&CxfValue::Int(0), &no_scope())
                .unwrap()
                .bit_eq(&Value::Integer(0))
        );
    }

    fn typed(value: &str, datatype: &str) -> CxfValue {
        CxfValue::typed(value, datatype)
    }

    #[test]
    fn typed_double_and_integer_and_boolean() {
        let xsd = |s: &str| format!("http://www.w3.org/2001/XMLSchema#{s}");
        assert!(
            ground_value(
                &typed("2.0", "http://www.w3.org/2001/XMLSchema#double"),
                &no_scope()
            )
            .unwrap()
            .bit_eq(&Value::Real(2.0))
        );
        assert!(
            ground_value(
                &typed("0.5", "http://www.w3.org/2001/XMLSchema#double"),
                &no_scope()
            )
            .unwrap()
            .bit_eq(&Value::Real(0.5))
        );
        assert!(
            ground_value(&typed("-7", &xsd("integer")), &no_scope())
                .unwrap()
                .bit_eq(&Value::Integer(-7))
        );
        assert!(
            ground_value(&typed("true", &xsd("boolean")), &no_scope())
                .unwrap()
                .bit_eq(&Value::Boolean(true))
        );
    }

    #[test]
    fn typed_integer_overflow_is_typed_error_not_panic() {
        // Type-domain boundary: a lexical past i64 must be GroundingFailed, not a panic.
        let r = ground_value(
            &typed(
                "99999999999999999999999",
                "http://www.w3.org/2001/XMLSchema#integer",
            ),
            &no_scope(),
        );
        assert!(matches!(
            r,
            Err(GroundErr::BadLiteral {
                want: "Integer",
                ..
            })
        ));
    }

    #[test]
    fn typed_double_garbage_is_typed_error() {
        let r = ground_value(
            &typed("not-a-number", "http://www.w3.org/2001/XMLSchema#double"),
            &no_scope(),
        );
        assert!(matches!(r, Err(GroundErr::BadLiteral { want: "Real", .. })));
    }

    #[test]
    fn typed_double_nan_literal_grounds_faithfully_to_nan_real() {
        // DECIDED + TESTED behavior (TESTING.md non-finite rule): a `#double` lexical of "NaN"
        // parses (f64::from_str accepts it) and grounds to Real(NaN) — a faithful lowering.
        // Parameter sites refuse it through `ground_param_value` instead (issue #362).
        let v = ground_value(
            &typed("NaN", "http://www.w3.org/2001/XMLSchema#double"),
            &no_scope(),
        )
        .unwrap();
        assert!(
            v.bit_eq(&Value::Real(f64::NAN)),
            "NaN literal grounds to Real(NaN) by bits"
        );
        // And infinity likewise (faithful).
        let inf = ground_value(
            &typed("inf", "http://www.w3.org/2001/XMLSchema#double"),
            &no_scope(),
        )
        .unwrap();
        assert!(inf.bit_eq(&Value::Real(f64::INFINITY)));
    }

    #[test]
    fn unknown_datatype_is_typed_error() {
        let r = ground_value(&typed("x", "http://example.org#widget"), &no_scope());
        assert!(matches!(r, Err(GroundErr::UnknownDatatype(_))));
    }

    #[test]
    fn expr_binding_resolves_sibling_then_fails_when_unbound() {
        // A scope with `a = 3` (Integer); `Expr("a + 1")` grounds to Integer(4).
        let siblings: IndexedEntries = [(Arc::from("a"), EvalResult::Scalar(Value::Integer(3)))]
            .into_iter()
            .collect();
        let root = ScopeFrame::root();
        let scope = ParamScope::with_enclosing(&root, &siblings);
        let v = ground_value(&CxfValue::Expr("a + 1".to_owned()), &scope).unwrap();
        assert!(v.bit_eq(&Value::Integer(4)));
        // An unbound symbol is a typed grounding failure, never a panic.
        let r = ground_value(
            &CxfValue::Expr("undefined_param + 1".to_owned()),
            &no_scope(),
        );
        assert!(matches!(r, Err(GroundErr::Expr(_))));
    }

    #[test]
    fn expr_evaluating_to_array_on_scalar_binding_is_non_scalar() {
        // Regression guard for the `Ok(_)` wildcard above: now that `EvalResult::Array` is a live
        // variant, an array-evaluating Expr on a SCALAR (non-array) parameter must still be the
        // typed NonScalar rejection, never a silent acceptance or a panic.
        for text in ["{1, 2}", "1:3", "fill(1.0, 2)"] {
            let r = ground_value(&CxfValue::Expr(text.to_owned()), &no_scope());
            assert!(
                matches!(r, Err(GroundErr::NonScalar)),
                "{text:?} on a scalar binding must be NonScalar, got {r:?}"
            );
        }
    }

    #[test]
    fn expr_binding_resolves_cdl_enum_reference() {
        let v = ground_value(
            &CxfValue::Expr("Buildings.Controls.OBC.CDL.Types.ZeroTime.NY2017".to_owned()),
            &no_scope(),
        )
        .unwrap();
        assert!(v.bit_eq(&Value::Enum {
            class: EnumClassId::ZERO_TIME,
            ordinal: 11,
        }));

        let invalid = ground_value(
            &CxfValue::Expr("Buildings.Controls.OBC.CDL.Types.ZeroTime.NY2051".to_owned()),
            &no_scope(),
        );
        assert!(matches!(invalid, Err(GroundErr::Expr(_))));
    }

    #[test]
    fn expr_binding_resolves_g36_enum_reference() {
        let v = ground_value(
            &CxfValue::Expr(
                "Buildings.Controls.OBC.ASHRAE.G36.Types.VentilationStandard.California_Title_24"
                    .to_owned(),
            ),
            &no_scope(),
        )
        .unwrap();
        assert!(v.bit_eq(&Value::Enum {
            class: EnumClassId::G36_VENTILATION_STANDARD,
            ordinal: 2,
        }));

        let invalid = ground_value(
            &CxfValue::Expr(
                "Buildings.Controls.OBC.ASHRAE.G36.Types.VentilationStandard.Title_25".to_owned(),
            ),
            &no_scope(),
        );
        assert!(matches!(invalid, Err(GroundErr::Expr(_))));
    }

    #[test]
    fn expr_binding_resolves_g36_integer_constants() {
        let occupied = ground_value(
            &CxfValue::Expr(
                "Buildings.Controls.OBC.ASHRAE.G36.Types.OperationModes.occupied".to_owned(),
            ),
            &no_scope(),
        )
        .unwrap();
        assert!(occupied.bit_eq(&Value::Integer(1)));

        let cooling = ground_value(
            &CxfValue::Expr(
                "Buildings.Controls.OBC.ASHRAE.G36.Types.ZoneStates.cooling".to_owned(),
            ),
            &no_scope(),
        )
        .unwrap();
        assert!(cooling.bit_eq(&Value::Integer(3)));
    }

    #[test]
    fn parameter_grounding_refuses_non_finite_literals_and_intermediates() {
        // Literal non-finite values: the final value is refused (not an intermediate).
        for (lexical, value) in [("NaN", "NaN"), ("INF", "inf"), ("-inf", "-inf")] {
            let r = ground_param_value(
                &typed(lexical, "http://www.w3.org/2001/XMLSchema#double"),
                &no_scope(),
            );
            assert!(
                matches!(r, Err(GroundErr::NonFinite { value: v, intermediate: false }) if v == value),
                "{lexical}: {r:?}"
            );
        }
        // Absorbed intermediates are refused at the node that produced them.
        for (text, value) in [
            ("integer(1/0)", "inf"),
            ("sign(0/0)", "NaN"),
            ("min(1/0, 3.0)", "inf"),
            ("(0/0) > 0", "NaN"),
            ("inf * 2", "inf"),
        ] {
            let r = ground_param_value(&CxfValue::Expr(text.to_owned()), &no_scope());
            assert!(
                matches!(r, Err(GroundErr::NonFinite { value: v, intermediate: true }) if v == value),
                "{text}: {r:?}"
            );
            assert_eq!(
                r.unwrap_err().diag_code(),
                oce_diag::DiagCode::NonFiniteParameter
            );
        }
        // The finite `inf` alias and finite extremes are untouched.
        let alias = ground_param_value(&CxfValue::Expr("inf".to_owned()), &no_scope()).unwrap();
        assert!(alias.bit_eq(&Value::Real(f64::MAX)));
        let tiny = ground_param_value(
            &typed("5e-324", "http://www.w3.org/2001/XMLSchema#double"),
            &no_scope(),
        )
        .unwrap();
        assert!(tiny.bit_eq(&Value::Real(f64::from_bits(1))));
        // Other failures keep `grounding-failed`.
        let unknown = ground_param_value(&CxfValue::Expr("nope".to_owned()), &no_scope());
        assert_eq!(
            unknown.unwrap_err().diag_code(),
            oce_diag::DiagCode::GroundingFailed
        );
    }

    #[test]
    fn a_datatype_is_read_only_as_an_exact_xml_schema_iri() {
        for (name, lexical, value) in [
            ("double", "2.5", Value::Real(2.5)),
            ("float", "2.5", Value::Real(2.5)),
            ("decimal", "2.5", Value::Real(2.5)),
            ("integer", "7", Value::Integer(7)),
            ("int", "7", Value::Integer(7)),
            ("long", "7", Value::Integer(7)),
            ("boolean", "true", Value::Boolean(true)),
        ] {
            let grounded = ground_typed(lexical, &format!("{XSD}{name}")).expect(name);
            assert!(grounded.bit_eq(&value), "{name}: {grounded:?}");
        }
        // Every other spelling, the old suffix reading's among them, names no datatype read here.
        for datatype in [
            "http://example.org/types/integer",
            "http://example.org#double",
            "urn:x:y/boolean",
            "xsd:foo/double",
            "xsd:double",
            "boolean",
            "https://www.w3.org/2001/XMLSchema#double",
            "http://www.w3.org/2001/XMLSchema#Double",
            "http://www.w3.org/2001/XMLSchema#string",
            "http://www.w3.org/2001/XMLSchema#short",
            "http://www.w3.org/2001/XMLSchema#unsignedInt",
            "http://www.w3.org/2001/XMLSchema#nonNegativeInteger",
            "http://www.w3.org/2001/XMLSchema#byte",
            "http://www.w3.org/2001/XMLSchema#double ",
            "http://www.w3.org/2001/XMLSchema#",
            "http://www.w3.org/2001/XMLSchema/double",
        ] {
            let error = ground_typed("1", datatype).expect_err(datatype);
            assert!(
                matches!(&error, GroundErr::UnknownDatatype(held) if held == datatype),
                "{datatype}: {error:?}"
            );
        }
    }

    #[test]
    fn an_unknown_datatype_is_held_and_quoted_as_a_visible_excerpt() {
        let long = format!("http://example.org/{}#double", "x".repeat(1 << 20));
        let error = ground_typed("1", &long).expect_err("refused");
        let held = format!("{}…", &long[..509]);
        assert!(
            matches!(&error, GroundErr::UnknownDatatype(h) if *h == held),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!(
                "typed literal datatype `{held}` is not an XML Schema datatype the engine reads; \
                 write it in full as `http://www.w3.org/2001/XMLSchema#` followed by `double`, \
                 `float`, `decimal`, `integer`, `int`, `long` or `boolean`"
            )
        );
        let bidi = ground_typed("1", "http://www.w3.org/2001/XML\u{202E}Schema#double")
            .expect_err("refused");
        assert!(
            bidi.to_string().starts_with(
                "typed literal datatype `http://www.w3.org/2001/XML\\u{202E}Schema#double` "
            ),
            "{bidi}"
        );
    }
}
