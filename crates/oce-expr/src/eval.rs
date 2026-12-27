//! Tree-walking evaluator for the scalar CDL binding subset (`02` §7).
//!
//! Pure and total within the public AST-depth contract: every path returns `Ok` or a typed
//! [`ExprError`] — never a panic, never an `unwrap` on a value. Integer arithmetic is checked
//! (overflow → [`ExprError::DomainError`]
//! rather than a debug-mode panic or a release-mode silent wrap). CDL numeric promotion (§7.1):
//! `Integer op Integer → Integer` for `+ - *`; `/` is always `Real`; any `Real` operand promotes.
//! `==` and `<>` compare two Integers, or two values of one enumeration type, and refuse every
//! other pair of operands with [`ExprError::UnsupportedEquality`] (issues #1186 and #1192).
//!
//! [`eval_node`] is the scalar-or-array entry point: array constructs route to the
//! [`crate::eval_array`] module, array-shaped built-in calls to
//! [`crate::eval_array_builtins`], subscripts to [`crate::eval_array_indexing`],
//! comprehensions to [`crate::eval_comprehension`], everything else through [`eval_scalar`]. In scalar operand position (operators, scalar built-in
//! arguments) an array is a typed [`ExprError::TypeError`] — element-wise operators are not
//! in the subset.

use alloc::{borrow::ToOwned, string::ToString, vec, vec::Vec};
use oce_model::{
    Value,
    determinism::{canonicalize_real, det_max, det_min},
};

use crate::math;
use crate::{BinOp, Builtin, BuiltinConst, EvalResult, ExprAst, ExprError, Scope, UnOp};

/// A numeric operand — Integer or Real — extracted from a [`Value`] for arithmetic.
#[derive(Clone, Copy)]
enum Num {
    /// An integer operand.
    I(i64),
    /// A real operand.
    R(f64),
}

impl Num {
    fn as_f64(self) -> f64 {
        match self {
            Num::I(v) => v as f64,
            Num::R(v) => v,
        }
    }
}

/// The static type name of a [`Value`], for [`ExprError::TypeError`] reporting.
pub(crate) fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Real(_) => "Real",
        Value::Integer(_) => "Integer",
        Value::Boolean(_) => "Boolean",
        Value::String(_) => "String",
        Value::Enum { .. } => "Enumeration",
    }
}

/// Extract a numeric operand, or a `TypeError` expecting a number.
fn num_of(v: &Value) -> Result<Num, ExprError> {
    match v {
        Value::Real(r) => Ok(Num::R(*r)),
        Value::Integer(i) => Ok(Num::I(*i)),
        other => Err(ExprError::TypeError {
            expected: "Real or Integer",
            found: type_name(other),
        }),
    }
}

/// Extract a boolean operand, or a `TypeError` expecting a Boolean.
fn bool_of(v: &Value) -> Result<bool, ExprError> {
    match v {
        Value::Boolean(b) => Ok(*b),
        other => Err(ExprError::TypeError {
            expected: "Boolean",
            found: type_name(other),
        }),
    }
}

/// Ground value of a named CDL constant (Buildings `CDL.Constants`; see [`BuiltinConst`]).
fn const_value(c: BuiltinConst) -> f64 {
    match c {
        // 2·asin(1.0) is π to f64; use the library constant for bit-exactness.
        BuiltinConst::Pi => core::f64::consts::PI,
        BuiltinConst::Eps => 1e-15,
        BuiltinConst::Small => 1e-37,
        BuiltinConst::Inf => f64::MAX,
    }
}

/// The single Real canonicalization choke point: every `Real` this crate produces — scalar or
/// array element — passes through here (NaN → the canonical bit pattern; `-0.0` preserved).
pub(crate) fn real(y: f64) -> Value {
    Value::Real(canonicalize_real(y))
}

/// Re-canonicalize a value read back from a [`Scope`] — the scope owner may have stored
/// arbitrary NaN bits.
pub(crate) fn canonicalize_value(v: &Value) -> Value {
    match v {
        Value::Real(r) => real(*r),
        other => other.clone(),
    }
}

/// Evaluate `ast` to an [`EvalResult`].
pub(crate) fn eval(ast: &ExprAst, scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    eval_node(ast, scope)
}

/// Evaluate `ast` to a scalar-or-array [`EvalResult`]. Array constructs route to
/// [`crate::eval_array`] and subscripts to [`crate::eval_array_indexing`]; a built-in call
/// may return either shape ([`eval_call`]); an identifier yields whatever shape the scope
/// holds (arrays are cloned and re-canonicalized, like the scalar read); everything else is
/// scalar.
pub(crate) fn eval_node(ast: &ExprAst, scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    if !is_scalar_form(ast) {
        crate::fuel::charge(1)?;
    }
    // Strict-finite grounding checks every node result as it is produced (identity otherwise).
    crate::eval_strict::check_result(eval_node_unchecked(ast, scope)?, scope)
}

fn eval_node_unchecked(ast: &ExprAst, scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    match ast {
        ExprAst::ArrayLit(elems) => crate::eval_array::eval_array_literal(elems, scope),
        ExprAst::Range { start, step, stop } => {
            crate::eval_array::eval_range(start, step.as_deref(), stop, scope)
        }
        ExprAst::Index { base, indices } => {
            crate::eval_array_indexing::eval_index(base, indices, scope)
        }
        ExprAst::Comprehension { body, iters } => {
            crate::eval_comprehension::eval_comprehension(body, iters, scope)
        }
        ExprAst::Call(b, args) => eval_call(*b, args, scope),
        ExprAst::Ident(name) => match scope.lookup(name) {
            Some(EvalResult::Scalar(v)) => Ok(EvalResult::Scalar(canonicalize_value(v))),
            Some(EvalResult::Array(a)) => {
                crate::fuel::charge(a.len())?;
                Ok(EvalResult::Array(a.canonicalized_clone()))
            }
            None => Err(ExprError::UnknownIdent {
                name: name.to_string(),
            }),
        },
        other => Ok(EvalResult::Scalar(eval_scalar(other, scope)?)),
    }
}

/// Whether `ast` is evaluated by [`eval_scalar`]'s own arms (literals, constants, enum
/// references, operators) rather than delegated to [`eval_node`]. Each AST node is charged one
/// fuel unit exactly once: by `eval_scalar` for these forms, by `eval_node` for the rest.
fn is_scalar_form(ast: &ExprAst) -> bool {
    matches!(
        ast,
        ExprAst::Real(_)
            | ExprAst::Int(_)
            | ExprAst::Bool(_)
            | ExprAst::Str(_)
            | ExprAst::Const(_)
            | ExprAst::EnumRef(_)
            | ExprAst::Unary(..)
            | ExprAst::Binary(..)
    )
}

/// Unwrap a scalar result; an array in scalar position is a typed error (element-wise
/// operators are not in the subset).
fn expect_scalar(r: EvalResult) -> Result<Value, ExprError> {
    match r {
        EvalResult::Scalar(v) => Ok(v),
        EvalResult::Array(_) => Err(ExprError::TypeError {
            expected: "a scalar operand",
            found: "array",
        }),
    }
}

/// Evaluate `ast` to a ground scalar [`Value`]. Total over every AST form: constructs that can
/// produce arrays (identifier, literal, range, built-in call) go through [`eval_node`] and
/// reject an array result with a typed error.
pub(crate) fn eval_scalar(ast: &ExprAst, scope: &dyn Scope) -> Result<Value, ExprError> {
    if is_scalar_form(ast) {
        crate::fuel::charge(1)?;
    }
    // Strict-finite grounding checks every node result as it is produced (identity otherwise).
    crate::eval_strict::check_scalar(eval_scalar_unchecked(ast, scope)?, scope)
}

fn eval_scalar_unchecked(ast: &ExprAst, scope: &dyn Scope) -> Result<Value, ExprError> {
    match ast {
        ExprAst::Real(r) => Ok(real(*r)),
        ExprAst::Int(i) => Ok(Value::Integer(*i)),
        ExprAst::Bool(b) => Ok(Value::Boolean(*b)),
        ExprAst::Str(s) => Ok(Value::String(s.clone())),
        ExprAst::Const(c) => Ok(real(const_value(*c))),
        ExprAst::EnumRef(name) => eval_enum_ref(name, scope),
        ExprAst::Unary(op, e) => eval_unary(*op, &eval_scalar(e, scope)?),
        ExprAst::Binary(op, a, b) => eval_binary_chain(*op, a, b, scope),
        ExprAst::Call(..)
        | ExprAst::Ident(_)
        | ExprAst::ArrayLit(_)
        | ExprAst::Range { .. }
        | ExprAst::Index { .. }
        | ExprAst::Comprehension { .. } => expect_scalar(eval_node(ast, scope)?),
    }
}

fn eval_enum_ref(name: &str, scope: &dyn Scope) -> Result<Value, ExprError> {
    let (class_name, literal) = name
        .rsplit_once('.')
        .ok_or_else(|| ExprError::UnknownIdent {
            name: name.to_owned(),
        })?;
    let class = scope.enum_class(class_name).ok_or_else(|| {
        // The class is resolved by its canonical path alone (issue #762); a path whose last
        // segment names a known enumeration is refused naming the spelling expected.
        match oce_model::enumeration_spelling_hint(class_name) {
            Some(row) => ExprError::NonCanonicalEnumeration {
                written: class_name.to_owned(),
                canonical: row.qualified_path,
                member: literal.to_owned(),
            },
            None => ExprError::UnknownIdent {
                name: class_name.to_owned(),
            },
        }
    })?;
    let ordinal = scope
        .enum_ordinal(class, literal)
        .ok_or_else(|| ExprError::UnknownIdent {
            name: name.to_owned(),
        })?;
    Ok(Value::Enum { class, ordinal })
}

fn eval_unary(op: UnOp, v: &Value) -> Result<Value, ExprError> {
    match op {
        UnOp::Neg => match num_of(v)? {
            Num::I(i) => Ok(Value::Integer(i.checked_neg().ok_or(
                ExprError::DomainError {
                    detail: "integer overflow in unary minus",
                },
            )?)),
            Num::R(r) => Ok(real(-r)),
        },
        UnOp::Not => Ok(Value::Boolean(!bool_of(v)?)),
    }
}

/// Evaluate `a op b` where `a` may head a left-deep chain (`x+y+z+…`) of any length.
///
/// The left spine is walked with an explicit stack instead of recursion, so stack use is bounded
/// by [`crate::nesting_depth`] (which does not count chain length) rather than by the chain's
/// term count. The order of every observable step is exactly the recursive order: each spine node
/// is charged one fuel unit on the way down (root first, charged by the caller), the leftmost
/// operand is evaluated, then each right operand in source order is evaluated, applied, and — for
/// every spine node below the root — checked by the strict-finite policy. The root's result is
/// checked by the calling [`eval_scalar`], as for every node.
fn eval_binary_chain(
    op: BinOp,
    a: &ExprAst,
    b: &ExprAst,
    scope: &dyn Scope,
) -> Result<Value, ExprError> {
    let ExprAst::Binary(..) = a else {
        return eval_binary(op, &eval_scalar(a, scope)?, &eval_scalar(b, scope)?);
    };
    let mut spine = vec![(op, b)];
    let mut leftmost = a;
    while let ExprAst::Binary(op, left, right) = leftmost {
        crate::fuel::charge(1)?;
        spine.push((*op, right.as_ref()));
        leftmost = left;
    }
    let mut acc = eval_scalar(leftmost, scope)?;
    while let Some((op, right)) = spine.pop() {
        acc = eval_binary(op, &acc, &eval_scalar(right, scope)?)?;
        if !spine.is_empty() {
            acc = crate::eval_strict::check_scalar(acc, scope)?;
        }
    }
    Ok(acc)
}

fn eval_binary(op: BinOp, a: &Value, b: &Value) -> Result<Value, ExprError> {
    match op {
        BinOp::Add | BinOp::Sub | BinOp::Mul => arith(op, num_of(a)?, num_of(b)?),
        // The `/` operator always yields Real (§6.1); IEEE semantics for a zero divisor (the
        // `div`/`mod`/`rem` built-ins are the ones that raise DivisionByZero).
        BinOp::Div => Ok(real(num_of(a)?.as_f64() / num_of(b)?.as_f64())),
        BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le => {
            Ok(Value::Boolean(compare_rel(op, num_of(a)?, num_of(b)?)))
        }
        BinOp::Eq | BinOp::Ne => {
            let equal = values_equal(op, a, b)?;
            Ok(Value::Boolean(if op == BinOp::Eq { equal } else { !equal }))
        }
        BinOp::And => Ok(Value::Boolean(bool_of(a)? && bool_of(b)?)),
        BinOp::Or => Ok(Value::Boolean(bool_of(a)? || bool_of(b)?)),
    }
}

/// Relational comparison (`> >= < <=`). Integer/Integer compares **exactly** as `i64`; any Real
/// operand promotes both to `f64` (an `i64 as f64` of both operands would lose precision above
/// 2^53, silently mis-ordering large integers; the large-integer regression pins this).
fn compare_rel(op: BinOp, a: Num, b: Num) -> bool {
    match (a, b) {
        (Num::I(x), Num::I(y)) => match op {
            BinOp::Gt => x > y,
            BinOp::Ge => x >= y,
            BinOp::Lt => x < y,
            _ => x <= y,
        },
        _ => {
            let (x, y) = (a.as_f64(), b.as_f64());
            match op {
                BinOp::Gt => x > y,
                BinOp::Ge => x >= y,
                BinOp::Lt => x < y,
                _ => x <= y,
            }
        }
    }
}

/// `+ - *` with CDL promotion: `Integer op Integer → Integer` (checked); any Real → Real.
fn arith(op: BinOp, a: Num, b: Num) -> Result<Value, ExprError> {
    match (a, b) {
        (Num::I(x), Num::I(y)) => {
            let r = match op {
                BinOp::Add => x.checked_add(y),
                BinOp::Sub => x.checked_sub(y),
                _ => x.checked_mul(y),
            };
            Ok(Value::Integer(r.ok_or(ExprError::DomainError {
                detail: "integer overflow",
            })?))
        }
        _ => {
            let (x, y) = (a.as_f64(), b.as_f64());
            Ok(real(match op {
                BinOp::Add => x + y,
                BinOp::Sub => x - y,
                _ => x * y,
            }))
        }
    }
}

/// Equality for `==`/`<>`, decided by the kind of each operand's **value** (issue #1186).
///
/// Two Integers compare exactly, and two values of one enumeration type are equal when they
/// are the same member. Every other pairing is [`ExprError::UnsupportedEquality`], naming
/// the operator and both kinds: a Boolean, a String or a Real on either side (so a mixed Integer
/// and Real pair, and an Integer expression made Real by `/` or a function, such as
/// `n / 2 == 1`), an Integer beside an enumeration value, and two values of different
/// enumeration types (issue #1192; each side is then named by its type's canonical class path,
/// a static string, so the error stays bounded). CDL §7.7.1 gives Booleans `and`,
/// `or`, `not` and `fill(..)` only and says nothing of Strings; Modelica, whose expressions CDL
/// limits, forbids `==` and `<>` on Reals outside a function; and exact equality of computed
/// Reals is fragile (`0.1 * 3 == 0.3` is false). The orderings in [`compare_rel`] are untouched.
///
/// This is the one place the rule lives. Both operands are already evaluated (the evaluator has
/// no short-circuit and no `if`), so every `==` and `<>` node of an expression that evaluates
/// has passed through here, in a parameter binding and in a conditional guard alike. The
/// wildcard arm fails closed: a value kind added later is refused until it is listed.
fn values_equal(op: BinOp, a: &Value, b: &Value) -> Result<bool, ExprError> {
    match (a, b) {
        (Value::Integer(x), Value::Integer(y)) => Ok(x == y),
        (
            Value::Enum {
                class: cx,
                ordinal: ox,
            },
            Value::Enum {
                class: cy,
                ordinal: oy,
            },
        ) if cx == cy => Ok(ox == oy),
        (Value::Enum { class: cx, .. }, Value::Enum { class: cy, .. }) => {
            // Modelica types `==` over one enumeration type; answering `false` here would let
            // a binding that compares two types ground silently.
            let path =
                |class| oce_model::enumeration_class_by_id(class).map(|row| row.qualified_path);
            let (left, right) = match (path(*cx), path(*cy)) {
                (Some(left), Some(right)) => (left, right),
                // A scope may hand out a class the model's table does not hold.
                _ => ("Enumeration", "an Enumeration of another type"),
            };
            Err(ExprError::UnsupportedEquality { op, left, right })
        }
        _ => Err(ExprError::UnsupportedEquality {
            op,
            left: type_name(a),
            right: type_name(b),
        }),
    }
}

/// Evaluate a built-in call, dispatching on the built-in's shape. Array-shaped built-ins
/// receive their arguments as scalar-or-array [`EvalResult`]s (via [`eval_node`]) and route to
/// [`crate::eval_array_builtins`]; scalar built-ins keep the scalar-only argument path, so an
/// array argument to one is the same typed [`ExprError::TypeError`] as before. Both paths
/// evaluate arguments left to right.
fn eval_call(b: Builtin, args: &[ExprAst], scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    match b {
        Builtin::Sum
        | Builtin::Size
        | Builtin::Fill
        | Builtin::Cat
        | Builtin::MinArr
        | Builtin::MaxArr => {
            let vals: Vec<EvalResult> = args
                .iter()
                .map(|a| eval_node(a, scope))
                .collect::<Result<_, _>>()?;
            crate::eval_array_builtins::eval_array_builtin(b, &vals)
        }
        _ => {
            let vals: Vec<Value> = args
                .iter()
                .map(|a| eval_scalar(a, scope))
                .collect::<Result<_, _>>()?;
            eval_scalar_call(b, &vals).map(EvalResult::Scalar)
        }
    }
}

/// Evaluate a scalar built-in over already-evaluated scalar arguments. Arity is already checked
/// by the parser; the slice patterns below keep evaluation panic-free even so (a mismatch
/// yields a typed error, never an index panic).
fn eval_scalar_call(b: Builtin, vals: &[Value]) -> Result<Value, ExprError> {
    match (b, vals) {
        (Builtin::Abs, [v]) => builtin_abs(v),
        (Builtin::Sign, [v]) => Ok(Value::Integer(builtin_sign(num_of(v)?))),
        (Builtin::Sqrt, [v]) => builtin_sqrt(num_of(v)?),
        (Builtin::Floor, [v]) => Ok(real(math::floor(num_of(v)?.as_f64()))),
        (Builtin::Ceil, [v]) => Ok(real(math::ceil(num_of(v)?.as_f64()))),
        (Builtin::Integer, [v]) => builtin_integer(num_of(v)?).map(Value::Integer),
        (Builtin::Div, [x, y]) => builtin_div(num_of(x)?, num_of(y)?),
        (Builtin::Mod, [x, y]) => builtin_mod(num_of(x)?, num_of(y)?),
        (Builtin::Rem, [x, y]) => builtin_rem(num_of(x)?, num_of(y)?),
        (Builtin::MinScalar, [x, y]) => Ok(min_max(num_of(x)?, num_of(y)?, true)),
        (Builtin::MaxScalar, [x, y]) => Ok(min_max(num_of(x)?, num_of(y)?, false)),
        _ => Err(ExprError::DomainError {
            detail: "built-in called with the wrong arity",
        }),
    }
}

fn builtin_abs(v: &Value) -> Result<Value, ExprError> {
    match num_of(v)? {
        Num::I(i) => Ok(Value::Integer(i.checked_abs().ok_or(
            ExprError::DomainError {
                detail: "integer overflow in abs",
            },
        )?)),
        Num::R(r) => Ok(real(r.abs())),
    }
}

/// `sign(v)` is **always Integer** (R10.3a) and `sign(0) == 0` — note `f64::signum(0.0) == 1.0`,
/// so the zero case is handled explicitly rather than via `signum`.
fn builtin_sign(n: Num) -> i64 {
    let f = n.as_f64();
    if f > 0.0 {
        1
    } else if f < 0.0 {
        -1
    } else {
        0
    }
}

fn builtin_sqrt(n: Num) -> Result<Value, ExprError> {
    let f = n.as_f64();
    if f < 0.0 {
        Err(ExprError::DomainError {
            detail: "sqrt of a negative value",
        })
    } else {
        Ok(real(math::sqrt(f)))
    }
}

/// The smallest Real whose floor is an Integer: `-2^63`, exactly `i64::MIN`.
const INTEGER_RANGE_START: f64 = -9_223_372_036_854_775_808.0;
/// The first Real past the Integer range: `2^63`, one more than `i64::MAX` (which `f64` cannot
/// represent; the largest `f64` below `2^63` is `2^63 - 1024`).
const INTEGER_RANGE_END: f64 = 9_223_372_036_854_775_808.0;

/// `integer(x)` = `floor(x)` as Integer (R10.1). An Integer argument passes through unchanged.
///
/// A Real whose floor lies outside `[-2^63, 2^63)` — including `NaN` and `±inf` — has no Integer
/// value and refuses with [`ExprError::DomainError`] (issue #374), in every evaluation mode. An
/// `as i64` cast would instead saturate (`integer(1e300)` would become `i64::MAX`) or map `NaN` to
/// `0`, turning a mistyped binding into a plausible-looking count. The runtime
/// `CDL.Conversions.RealToInteger` block keeps its saturating cast deliberately: a running control
/// loop must emit an output every tick, while a load can refuse.
fn builtin_integer(n: Num) -> Result<i64, ExprError> {
    match n {
        Num::I(i) => Ok(i),
        Num::R(r) => {
            let floored = math::floor(r);
            // `NaN` fails both comparisons, so it refuses here too.
            if (INTEGER_RANGE_START..INTEGER_RANGE_END).contains(&floored) {
                // In range and integral, so the cast is exact.
                Ok(floored as i64)
            } else {
                Err(ExprError::DomainError {
                    detail: "integer() argument is outside the Integer range [-2^63, 2^63)",
                })
            }
        }
    }
}

/// `div(x, y)` — truncate toward zero; Integer iff both operands Integer (R10.1/R10.3b).
fn builtin_div(x: Num, y: Num) -> Result<Value, ExprError> {
    match (x, y) {
        (Num::I(a), Num::I(b)) => {
            if b == 0 {
                return Err(ExprError::DivisionByZero);
            }
            a.checked_div(b)
                .map(Value::Integer)
                .ok_or(ExprError::DomainError {
                    detail: "integer overflow in div",
                })
        }
        _ => {
            let (a, b) = (x.as_f64(), y.as_f64());
            if b == 0.0 {
                return Err(ExprError::DivisionByZero);
            }
            Ok(real(math::trunc(a / b)))
        }
    }
}

/// `mod(x, y)` = `x - floor(x/y)*y`, result has the sign of `y` (R10.2).
fn builtin_mod(x: Num, y: Num) -> Result<Value, ExprError> {
    match (x, y) {
        (Num::I(a), Num::I(b)) => {
            if b == 0 {
                return Err(ExprError::DivisionByZero);
            }
            // The intermediate `q*b` can overflow `i64` even when the true `mod` fits (e.g.
            // `mod(i64::MIN, 3)`), so compute in `i128`; `|result| < |b| <= i64::MAX` always
            // fits back into `i64`.
            let (a, b) = (i128::from(a), i128::from(b));
            let q = ifloordiv_i128(a, b);
            Ok(Value::Integer((a - q * b) as i64))
        }
        _ => {
            let (a, b) = (x.as_f64(), y.as_f64());
            if b == 0.0 {
                return Err(ExprError::DivisionByZero);
            }
            Ok(real(a - math::floor(a / b) * b))
        }
    }
}

/// `rem(x, y)` = `x - div(x,y)*y`, result has the sign of `x`, with `div(x,y)*y + rem == x`
/// (R10.2). For integers this is Rust's `%` (dividend-signed remainder).
fn builtin_rem(x: Num, y: Num) -> Result<Value, ExprError> {
    match (x, y) {
        (Num::I(a), Num::I(b)) => {
            if b == 0 {
                return Err(ExprError::DivisionByZero);
            }
            a.checked_rem(b)
                .map(Value::Integer)
                .ok_or(ExprError::DomainError {
                    detail: "integer overflow in rem",
                })
        }
        _ => {
            let (a, b) = (x.as_f64(), y.as_f64());
            if b == 0.0 {
                return Err(ExprError::DivisionByZero);
            }
            Ok(real(a - math::trunc(a / b) * b))
        }
    }
}

/// Integer floor division `floor(x / y)` in `i128` (caller guarantees `y != 0`). Differs from
/// the `/` truncate-toward-zero quotient when the operands have opposite signs and the division
/// is inexact. `i128` avoids any intermediate overflow for operands derived from `i64` values,
/// including a full-width range span such as `i64::MAX - i64::MIN`.
pub(crate) fn ifloordiv_i128(x: i128, y: i128) -> i128 {
    let q = x / y;
    let r = x % y;
    if r != 0 && ((r < 0) != (y < 0)) {
        q - 1
    } else {
        q
    }
}

/// Scalar `min`/`max`: Integer iff both Integer, else Real (promoted). `want_min` selects min.
///
/// A single NaN operand (only reachable via a scope identifier already bound to `Real(NaN)`) is
/// dropped; a NaN-only Real result is canonicalized for bit-stable determinism. The same Real-output
/// canonicalization applies to NaN flowing through arithmetic and `floor`/`ceil`; ground binding
/// values are not normally NaN.
fn min_max(x: Num, y: Num, want_min: bool) -> Value {
    match (x, y) {
        (Num::I(a), Num::I(b)) => Value::Integer(if want_min { a.min(b) } else { a.max(b) }),
        _ => {
            let (a, b) = (x.as_f64(), y.as_f64());
            if want_min {
                real(det_min(a, b))
            } else {
                real(det_max(a, b))
            }
        }
    }
}
