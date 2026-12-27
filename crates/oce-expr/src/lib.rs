#![forbid(unsafe_code)]
#![cfg_attr(not(any(feature = "std", test)), no_std)]
// `clippy.toml` lists every `std`-only float method; the core calls `math` (libm) instead (#399).
#![deny(clippy::disallowed_methods)]
// `clippy.toml` lists `std`'s hash collections; the core uses ordered collections only (#398).
#![deny(clippy::disallowed_types)]
//! `oce-expr` — the CDL §7.7.2 binding-expression parser/evaluator for the Open Control
//! Engine.
//!
//! Parameter/constant *bindings* may carry a restricted, closed-world expression language
//! (literals, identifier references, arithmetic/relational/boolean operators, the §7.7.2
//! built-in function set, and 1-D array literals/ranges/indexing/comprehensions).
//! `oce-expr` parses
//! opaque CDL binding text into an [`ExprAst`] and evaluates it against a [`Scope`] to a ground
//! value. It is **Group A** (no store, no database), pure, total through typed depth/size
//! rejections and a deterministic per-evaluation work budget ([`MAX_EVAL_FUEL`], counted in
//! operations through a thread-local meter, never time), and never reads the clock, connectors,
//! or computation-affecting attributes (R11).
//!
//! Without its default `std` feature the crate is `no_std + alloc`; the work meter is then one
//! program-wide slot, so a `no_std` host evaluates from one execution context at a time
//! (`docs/architecture.md`, "Embeddability posture").
//!
//! # Scalar subset
//!
//! This crate implements the scalar grounding subset that the `oce-cxf` resolver needs to fold
//! parameter/constant bindings (`02-type-system-and-values.md` §6–7):
//!
//! - **Literals** — `Real`, `Integer`, `Boolean`, `String`.
//! - **Constants** — `pi`/`eps`/`small` from Buildings `CDL.Constants`, plus the retained
//!   `inf` Modelica-alias compatibility constant (bare or `…Constants.<name>` qualified),
//!   [`BuiltinConst`].
//! - **Identifier references** — resolved against a [`Scope`] (other in-scope params/constants).
//! - **Operators** — unary `-`/`not`; binary `+ - * /`, the orderings `> >= < <=` on Reals and
//!   Integers, `==`/`<>`, `and`/`or`.
//! - **Equality** — `==` and `<>` compare two Integers, or two values of one enumeration type,
//!   and nothing else: a Boolean, a String or a Real on either side is
//!   [`ExprError::UnsupportedEquality`] (issue #1186; see "Equality" below).
//! - **Scalar built-ins** — `abs sign sqrt div mod rem floor ceil integer min max` (2-arg
//!   `min`/`max`), with the exact CDL numeric promotion and R10.x semantics.
//!
//! # Equality
//!
//! CDL §7.7.1 lists the relations `> >= < <= == <>` for Real and Integer parameters and gives
//! Boolean parameters `and`, `or`, `not` and `fill(..)` only; it says its expressions are
//! Modelica's with a limited set, and Modelica forbids `==` and `<>` on Reals outside a
//! function. So `==` and `<>` are decided by the kind of each operand's **value**, at
//! evaluation, and are accepted for exactly two pairings:
//!
//! - two Integers, compared exactly;
//! - two values of one enumeration type. This is beyond the published text: the guards of the
//!   reference Guideline 36 library are written with it.
//!
//! Every other pairing is [`ExprError::UnsupportedEquality`], which names the operator and both
//! kinds: a Boolean, a String or a Real on either side, a mixed Integer and Real pair, an
//! Integer made Real by `/` or a function (`n / 2 == 1`), an Integer beside an enumeration
//! value, and two values of different enumeration types, as Modelica types the operator (issue
//! #1192). The orderings are untouched: `x >= 1.5 and x <= 1.5` decides what `x == 1.5` would,
//! and `abs(x - 1.5) <= tol` tests against a tolerance the author chooses. An Integer division
//! is not a substitute for `/`: `div(n, 2) == 1` holds for `n = 3`, where `n / 2 == 1` does
//! not; write `n == 2`, or `n / 2 >= 1 and n / 2 <= 1`. A String can still
//! be written and be a parameter's value; no operator reads one (issue #1185 tracks how its
//! escapes are read).
//!
//! The other form this crate reads beyond the published text is the bare constant names `pi`,
//! `eps`, `small` and `inf`, which hide a parameter of the same name (issue #1184).
//!
//! ```
//! use oce_expr::{BinOp, EvalResult, ExprError, Scope, eval_str};
//! use oce_model::Value;
//!
//! struct Empty;
//! impl Scope for Empty {
//!     fn lookup(&self, _: &str) -> Option<&EvalResult> {
//!         None
//!     }
//! }
//!
//! // `/` always yields a Real, so this is a Real comparison however it is spelt.
//! assert!(matches!(
//!     eval_str("4 / 2 == 2", &Empty),
//!     Err(ExprError::UnsupportedEquality {
//!         op: BinOp::Eq,
//!         left: "Real",
//!         right: "Integer",
//!         ..
//!     })
//! ));
//! let Ok(EvalResult::Scalar(same)) = eval_str("4 == 2 * 2", &Empty) else {
//!     panic!("two Integers compare");
//! };
//! assert!(same.bit_eq(&Value::Boolean(true)));
//! ```
//!
//! # 1-D arrays
//!
//! Brace literals (`{a, b, c}`) and ranges (`a:b`, `a:step:b`) evaluate to an [`ArrayValue`]
//! carried by [`EvalResult::Array`]: homogeneous element type, flat storage, Real elements
//! NaN-canonicalized, element count capped at 2^20 (a larger construct is
//! [`ExprError::ArrayTooLarge`], checked before any allocation). An array in scalar operand
//! position is a [`ExprError::TypeError`] — element-wise operators are not in the subset.
//!
//! # Array built-ins
//!
//! The array-shaped §7.7.2 built-ins evaluate over those arrays: `sum(A)`, one-argument
//! `min(A)`/`max(A)`, `fill(x, n)`, `size(A)`/`size(A, i)`, and `cat(1, A, B, …)`. Reductions
//! fold strictly left to right (no reassociation, no FMA), so result bits are deterministic;
//! `sum` over an empty numeric array is the element-type identity (`Real(0.0)` / `Integer(0)`),
//! while an empty `min`/`max` is [`ExprError::EmptyArray`]. Anything 2-D-shaped — a `fill`
//! with more than one extent, `size(A, 2)`, a `cat` dimension other than 1 — is a typed
//! error naming the deferral.
//!
//! ```
//! use oce_expr::{EvalResult, Scope, eval_str};
//! use oce_model::Value;
//!
//! struct Empty;
//! impl Scope for Empty {
//!     fn lookup(&self, _: &str) -> Option<&EvalResult> {
//!         None
//!     }
//! }
//!
//! let EvalResult::Scalar(total) = eval_str("sum(1:100)", &Empty).unwrap() else {
//!     panic!("sum reduces to a scalar");
//! };
//! assert!(total.bit_eq(&Value::Integer(5050)));
//! ```
//!
//! # Indexing
//!
//! `A[i]` reads one element of a 1-D array: the base must evaluate to an array, the subscript
//! to an **Integer** scalar — there is no Real coercion, so `A[1.0]` is
//! [`ExprError::NonIntegerIndex`] — and CDL/Modelica indexing is 1-based, so `i < 1` or
//! `i > size(A, 1)` is [`ExprError::IndexOutOfBounds`]. Indexing binds tighter than the unary
//! sign (`-A[i]` is `-(A[i])`) and composes with any array-producing expression
//! (`(1:5)[3]`, `size(A)[1]`).
//!
//! # Comprehensions
//!
//! `{e for i in r}` evaluates the iteration source `r` to an array, binds the iterator name
//! to each element **in source order** in a child scope layered over the outer one (the
//! iterator shadows an outer binding of the same name), and collects the scalar body results
//! under the same element-type promotion rules as array literals. `sum(e for i in r)` is
//! reduction sugar: the comprehension array becomes `sum`'s argument (only `sum` takes the
//! sugar). `for` and `in` are *contextual* keywords — an identifier named `for` anywhere else
//! still parses as an identifier. An empty iteration source never evaluates the body, so the
//! result's element type is unknowable: it is [`ExprError::EmptyArray`], the same policy as
//! `{}`. Multi-iterator syntax (`{e for i in r, j in s}`) parses as the reserved surface but
//! is rejected at evaluation with a typed error naming the deferral.
//!
//! Still deferred: array slicing (`A[a:b]`), 2-D/matrix constructors (`[a, b; c, d]`),
//! multi-subscript indexing (`A[i, j]`) and multi-iterator comprehensions, and the
//! `Modelica.Math.*` alias whitelist. They appear in `02` §7.4 and are reserved here via
//! `#[non_exhaustive]` so adding them is not a breaking change; encountering them in a
//! binding today is a typed error, never a panic.
//!
//! The public surface below (`parse`/`eval`/`eval_str`, [`ExprAst`], [`Scope`], [`EvalResult`],
//! [`ExprError`]) is the **stable contract** the `oce-cxf` resolver binds to.

// `no_std + alloc` without the `std` feature (docs/architecture.md, "Embeddability posture"):
// `alloc` is the floor, so a build with neither feature is refused here rather than failing
// on the first `Vec`.
extern crate alloc;

#[cfg(not(feature = "alloc"))]
compile_error!(
    "`oce-expr` needs the `alloc` feature: build with the default `std` feature, or with \
     `--no-default-features --features alloc`"
);

use alloc::{boxed::Box, string::String, sync::Arc, vec, vec::Vec};

use oce_model::{EnumClassId, Value, ValueType};

#[cfg(test)]
mod error_texts_tests;
mod eval;
mod eval_array;
mod eval_array_builtins;
#[cfg(test)]
mod eval_array_builtins_tests;
mod eval_array_indexing;
#[cfg(test)]
mod eval_array_indexing_tests;
#[cfg(test)]
mod eval_array_tests;
mod eval_comprehension;
#[cfg(test)]
mod eval_comprehension_tests;
#[cfg(test)]
mod eval_enumeration_tests;
#[cfg(test)]
mod eval_equality_tests;
mod eval_strict;
#[cfg(test)]
mod eval_strict_tests;
mod fuel;
#[cfg(test)]
mod fuel_tests;
mod lex;
mod math;
mod parse;
#[cfg(test)]
mod parse_tests;
#[cfg(test)]
mod tests;

pub use fuel::{MAX_EVAL_FUEL, eval_fuel_remaining, spend_eval_fuel, with_eval_budget};

/// Maximum supported parser-entry and AST nesting depth.
///
/// The parser metric counts simultaneously live guarded parse entries; the AST metric
/// ([`nesting_depth`]) counts a leaf at depth one and does not count the length of a
/// left-associative operator chain, so `a+b+…` is bounded by [`MAX_EXPR_NODES`], not by this
/// limit. Both reject only when the metric exceeds 64, so 64 is accepted and 65 is rejected. A 2 MiB debug thread exhausted its stack at 196 nested parentheses; the parser cap
/// admits 31 nested parenthesis/brace/call levels or 62 unary signs, leaving roughly 6× stack
/// headroom for the parenthesis case and about 16× headroom over the deepest measured real binding
/// (AST depth four).
pub const MAX_NESTING_DEPTH: usize = 64;

/// Maximum number of AST nodes an expression parser may construct.
///
/// Construction is rejected before node 4097 is created. The resulting maximum drop depth is at
/// most 4096, about 3.7× below the tightest measured safe recursive-drop size of 15,000 nodes on a
/// 2 MiB debug thread.
pub const MAX_EXPR_NODES: usize = 4096;

/// A parsed binding expression. Parse-produced trees contain at most [`MAX_EXPR_NODES`] nodes and
/// have nesting depth at most [`MAX_NESTING_DEPTH`]. Unknown functions are **not representable** —
/// rejected during parse/resolve (R9). The still-deferred `02` §7.4 constructs (slicing,
/// matrices) remain reserved via `#[non_exhaustive]`.
///
/// A host may hand-build a deeper tree, but then owns the consequences: `Drop`, `Clone`, and
/// `Debug` recurse over that tree. [`eval()`] rejects trees deeper than the supported nesting
/// limit before walking them.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ExprAst {
    /// A ground real literal.
    Real(f64),
    /// A ground integer literal.
    Int(i64),
    /// A ground boolean literal.
    Bool(bool),
    /// A ground string literal (metadata only — never a tick signal, §7.8).
    Str(Arc<str>),
    /// A reference to another in-scope parameter/constant, resolved during propagation.
    Ident(Arc<str>),
    /// A named CDL constant (`pi`/`eps`/`small`/`inf`), folded to a `Real` at evaluation.
    Const(BuiltinConst),
    /// A qualified enum reference such as `CDL.Types.ZeroTime.NY2017`.
    EnumRef(Arc<str>),
    /// A unary operator applied to one operand.
    Unary(UnOp, Box<ExprAst>),
    /// A binary operator applied to two operands.
    Binary(BinOp, Box<ExprAst>, Box<ExprAst>),
    /// A call to one of the closed §7.7.2 built-in functions (R9).
    Call(Builtin, Vec<ExprAst>),
    /// A 1-D brace array literal `{a, b, c}`. `{}` is representable and evaluates to
    /// [`ExprError::EmptyArray`] — its element type is unknowable.
    ArrayLit(Vec<ExprAst>),
    /// A range `start:stop` or `start:step:stop`; `a:b` is `a:1:b`. Elements run from `start`
    /// in `step` strides while they remain on the `stop` side of the sequence (an empty range
    /// is legal).
    Range {
        /// The first element (also the anchor of the closed-form element formula).
        start: Box<ExprAst>,
        /// The stride between consecutive elements; `None` means a step of one.
        step: Option<Box<ExprAst>>,
        /// The inclusive bound: the last element never steps past it.
        stop: Box<ExprAst>,
    },
    /// A postfix subscript `base[i]` (`02` §7.4). Chains like `A[1][2]` parse as nested
    /// `Index` nodes; a multi-subscript `A[i, j]` parses (one node, several `indices`) but is
    /// rejected at evaluation while arrays are 1-D. Subscripts are 1-based Integer scalars —
    /// a range subscript (`A[a:b]` slicing) never reaches the AST; the parser rejects it.
    Index {
        /// The expression being indexed; must evaluate to an array.
        base: Box<ExprAst>,
        /// One subscript per dimension, left to right; only a single subscript evaluates
        /// today.
        indices: Vec<ExprAst>,
    },
    /// An array comprehension `{e for i in r}` (`02` §7.4), also produced as `sum`'s argument
    /// by the reduction sugar `sum(e for i in r)`. The body is evaluated once per element of
    /// the iteration source, in source order, with the iterator name bound in a child scope
    /// that shadows any outer binding of the same name.
    Comprehension {
        /// The body expression, evaluated once per iteration to a scalar.
        body: Box<ExprAst>,
        /// The `i in r` clauses, in source order. Multi-iterator syntax parses (one node,
        /// several clauses — the reserved surface) but is rejected at evaluation while
        /// comprehensions are single-iterator.
        iters: Vec<(Arc<str>, ExprAst)>,
    },
}

/// A named fold-time constant from Buildings `CDL.Constants` (§6.1), plus the retained
/// `inf` compatibility alias. Each folds to a ground `Real`.
///
/// `pi`, `eps`, and `small` track the source-verified Buildings
/// `Buildings.Controls.OBC.CDL.Constants` module. `inf` is not defined by that package; Open Control
/// Engine retains it as a closed-world `Modelica.Constants.inf` alias for compatibility with
/// existing expression bindings, and pins it to the largest finite `f64`.
///
/// Arithmetic on the alias is therefore ordinary **finite** arithmetic on `f64::MAX`, not
/// Modelica's IEEE-infinity arithmetic (issue #374): `inf/inf` is `1.0`, `inf-inf` is `0.0`,
/// `inf+1` is `f64::MAX` (the `1` is below half an ulp), `-inf` is `f64::MIN`, `inf > x` holds for
/// every other finite `x`, and `integer(inf)` is outside the Integer range and refuses. Only a
/// result that overflows `f64` (`inf*2`, `inf+inf`) becomes IEEE `+∞`, which the load-time
/// strict-finite evaluator ([`eval_finite`]) refuses. A binding that needs "unbounded" should
/// use the alias for comparison or pass-through, not as an arithmetic operand.
///
/// Note: this `inf` is distinct from an IEEE `±∞` literal. The spelled-out `-Inf`/`+Inf` Real
/// literals of §6.1 are a CXF typed-value serialization concern parsed by `oce-cxf`, not part of
/// this expression grammar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum BuiltinConst {
    /// `pi` — the ratio of a circle's circumference to its diameter (`2·asin(1)`, == `f64` `PI`).
    Pi,
    /// `eps` — the Buildings CDL comparison tolerance (`1e-15`).
    Eps,
    /// `small` — the Buildings CDL representability floor (`1e-37`).
    Small,
    /// `inf` — retained `Modelica.Constants.inf` alias (`f64::MAX`); not IEEE `∞`.
    Inf,
}

/// A unary operator (§6.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum UnOp {
    /// Arithmetic negation (`-x`); type-preserving over the numeric types.
    Neg,
    /// Logical negation (`not b`); Boolean only.
    Not,
}

/// A binary operator (§6.1). Arithmetic, relational, and boolean operators share one enum; the
/// evaluator dispatches result typing per CDL promotion (§7.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum BinOp {
    /// `+` — `Integer+Integer → Integer`; any `Real` operand promotes to `Real`.
    Add,
    /// `-` — same promotion as `+`.
    Sub,
    /// `*` — same promotion as `+`.
    Mul,
    /// `/` — **always** yields `Real` (`3/2 == 1.5`, never `1`).
    Div,
    /// `>` — numeric comparison → `Boolean`.
    Gt,
    /// `>=` — numeric comparison → `Boolean`.
    Ge,
    /// `<` — numeric comparison → `Boolean`.
    Lt,
    /// `<=` — numeric comparison → `Boolean`.
    Le,
    /// `==` — equality of two Integers, or of two values of one enumeration type → `Boolean`.
    /// Any other pair of operands is [`ExprError::UnsupportedEquality`].
    Eq,
    /// `<>` — inequality (CDL/Modelica "not equal"), same operand kinds as `==` → `Boolean`.
    Ne,
    /// `and` — Boolean operands only → `Boolean`.
    And,
    /// `or` — Boolean operands only → `Boolean`.
    Or,
}

/// The closed §7.7.2 built-in function set — scalar built-ins plus the array-shaped
/// `sum`/`size`/`fill`/`cat` and the one-argument `min`/`max` reductions (R9: anything outside
/// this set is rejected at parse). `min`/`max` resolve by arity: one argument maps to
/// [`Builtin::MinArr`]/[`Builtin::MaxArr`], two to the scalar forms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Builtin {
    /// `abs(v)` — absolute value (type-preserving).
    Abs,
    /// `sign(v)` — `-1`/`0`/`1`, **always Integer** result (R10.3a).
    Sign,
    /// `sqrt(v)` — requires `v ≥ 0` else a domain error (R10.4); Real result.
    Sqrt,
    /// `div(x, y)` — quotient truncated toward zero (R10.1); Integer iff both Integer.
    Div,
    /// `mod(x, y)` — `x - floor(x/y)*y`, sign of `y` (R10.2).
    Mod,
    /// `rem(x, y)` — remainder, sign of `x`, with `div(x,y)*y + rem(x,y) == x` (R10.2).
    Rem,
    /// `floor(x)` — largest integer ≤ `x`, returned as Real (R10.3).
    Floor,
    /// `ceil(x)` — smallest integer ≥ `x`, returned as Real (R10.3).
    Ceil,
    /// `integer(x)` — `floor` cast to Integer (R10.1/R10.3).
    Integer,
    /// `min(x, y)` — minimum of two scalars; promoted numeric type.
    MinScalar,
    /// `max(x, y)` — maximum of two scalars; promoted numeric type.
    MaxScalar,
    /// `sum(A)` — left-to-right fold over a numeric array; the empty sum is the element-type
    /// identity (`Real(0.0)` / `Integer(0)`, provisional under R10.6).
    Sum,
    /// `size(A)` — the shape vector `{n}`; `size(A, i)` — the scalar extent of dimension `i`.
    Size,
    /// `fill(x, n)` — an `n`-element array of copies of the scalar `x`.
    Fill,
    /// `cat(k, A, B, …)` — concatenation along dimension `k` (arrays are 1-D: only `k == 1`).
    Cat,
    /// `min(A)` — smallest element of a non-empty numeric array.
    MinArr,
    /// `max(A)` — largest element of a non-empty numeric array.
    MaxArr,
}

/// A fully-evaluated binding result: a scalar or a 1-D array. Further result shapes remain
/// reserved via `#[non_exhaustive]`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum EvalResult {
    /// A scalar ground value.
    Scalar(Value),
    /// A 1-D array of ground values (a `{…}` literal or an `a:b` range).
    Array(ArrayValue),
}

/// A rectangular array of ground scalar [`Value`]s, produced by evaluating a `{…}` literal or
/// an `a:b`/`a:step:b` range.
///
/// Fields are private so the invariants cannot be broken after construction:
///
/// - `data.len()` equals the element count of the shape (`n` for [`Shape::D1`]).
/// - Every element's [`Value::value_type`] equals the array's element type — arrays are
///   homogeneous; the promotion to `Real` already happened during evaluation.
/// - Every `Real` element has passed the crate's NaN canonicalization choke point
///   ([`oce_model::determinism::canonicalize_real`]), so element bits are deterministic.
///   `-0.0` is preserved (only NaN is canonicalized).
/// - The element count never exceeds the crate array cap (2^20 = 1,048,576 elements); a
///   larger construct is rejected with [`ExprError::ArrayTooLarge`] before any allocation.
///
/// Storage is a flat, row-major `Vec<Value>` — never nested. Construction is crate-internal;
/// consumers read through the accessors.
///
/// ```
/// use oce_expr::{EvalResult, Scope, eval_str};
/// use oce_model::{Value, ValueType};
///
/// struct Empty;
/// impl Scope for Empty {
///     fn lookup(&self, _: &str) -> Option<&EvalResult> {
///         None
///     }
/// }
///
/// // `2:2:8` steps by two through the inclusive bound: four Integer elements.
/// let EvalResult::Array(a) = eval_str("2:2:8", &Empty).unwrap() else {
///     panic!("a range evaluates to an array");
/// };
/// assert_eq!(a.elem_type(), ValueType::Integer);
/// assert_eq!(a.len(), 4);
/// assert!(a.as_slice()[3].bit_eq(&Value::Integer(8)));
/// ```
#[derive(Clone, Debug)]
pub struct ArrayValue {
    /// The homogeneous type of every element in `data`.
    elem_type: ValueType,
    /// The rectangular shape; `data.len()` equals its element count.
    shape: Shape,
    /// The elements, flat and row-major.
    data: Vec<Value>,
}

impl ArrayValue {
    /// The homogeneous element type of this array.
    #[must_use]
    pub fn elem_type(&self) -> ValueType {
        self.elem_type
    }

    /// The rectangular shape. Every array this crate produces today is [`Shape::D1`].
    #[must_use]
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// Total number of elements.
    #[must_use]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// `true` when the array has no elements — a legal outcome (e.g. the empty range `5:3`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// The elements in flat row-major order.
    #[must_use]
    pub fn as_slice(&self) -> &[Value] {
        &self.data
    }
}

/// The rectangular shape of an [`ArrayValue`].
///
/// Only [`Shape::D1`] is produced today. [`Shape::D2`] is declared for the planned 2-D subset —
/// matrix constructors are still rejected at parse — so downstream matches can be written once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Shape {
    /// A vector of `n` elements.
    D1(usize),
    /// A `rows × cols` matrix, stored row-major. Never constructed yet.
    D2 {
        /// Number of rows.
        rows: usize,
        /// Number of columns.
        cols: usize,
    },
}

/// The source spelling of the operator an [`ExprError::UnsupportedEquality`] names.
fn equality_symbol(op: BinOp) -> &'static str {
    if op == BinOp::Ne { "<>" } else { "==" }
}

/// The member a [`ExprError::NonCanonicalEnumeration`] names as the spelling expected: `member`
/// itself when the enumeration at `canonical` has a member of exactly that name, else the
/// placeholder `<member>`.
#[must_use]
pub fn expected_member<'a>(canonical: &str, member: &'a str) -> &'a str {
    let known = oce_model::enumeration_class_by_path(canonical)
        .is_some_and(|row| row.member_value(member).is_some());
    if known { member } else { "<member>" }
}

/// Resolves identifiers to ground values during evaluation. Implemented over the in-scope
/// parameter/constant table that the `oce-cxf` resolver supplies. Pure and total: never reads
/// attributes, connectors, or time (R11).
///
/// `enum_class`/`enum_ordinal` back enumeration-reference grounding (`02` §7.4): evaluating an
/// [`ExprAst::EnumRef`] calls both to resolve the class and ordinal. The default
/// implementations return `None` — a convenience for scopes that never see enum references,
/// which then need only provide [`Scope::lookup`] (an enum reference against such a scope is a
/// typed [`ExprError::UnknownIdent`]).
pub trait Scope {
    /// Look up a parameter/constant by name, borrowing its already-evaluated value.
    fn lookup(&self, name: &str) -> Option<&EvalResult>;

    /// Resolve an enumeration class written by its canonical class path
    /// (`Buildings.Controls.OBC.CDL.Types.SimpleController`) to its id; any other spelling is `None`.
    fn enum_class(&self, _qualified: &str) -> Option<EnumClassId> {
        None
    }

    /// Resolve an enumeration literal within a class to its 1-based ordinal.
    fn enum_ordinal(&self, _class: EnumClassId, _literal: &str) -> Option<u32> {
        None
    }

    /// Whether evaluation under this scope must refuse every non-finite Real it produces.
    ///
    /// `false` (the default) keeps the IEEE propagation semantics [`eval()`] documents. The strict
    /// entry points [`eval_finite`] / [`eval_str_finite`] wrap the caller's scope so this answers
    /// `true`; a scope that layers over another (a comprehension iteration) forwards it. Callers
    /// never need to override it themselves.
    fn requires_finite(&self) -> bool {
        false
    }
}

/// A typed expression error (never a panic; R10/R11). `#[non_exhaustive]` keeps room for the
/// variants the still-deferred `02` §7.4 constructs (comprehensions, 2-D arrays) will need.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ExprError {
    /// Parser-entry or AST nesting exceeded [`MAX_NESTING_DEPTH`].
    #[error("expression nesting exceeds the supported depth ({limit})")]
    #[non_exhaustive]
    NestingTooDeep {
        /// The supported nesting limit.
        limit: usize,
    },
    /// AST construction would exceed [`MAX_EXPR_NODES`].
    #[error("expression exceeds the supported node count ({limit})")]
    #[non_exhaustive]
    ExpressionTooLarge {
        /// The supported AST node limit.
        limit: usize,
    },
    /// A parse failure with a human-readable detail.
    #[error("expression parse error: {detail}")]
    #[non_exhaustive]
    Parse {
        /// What the parser refused.
        detail: String,
    },
    /// A function outside the §7.7.2 table (and §7.3 whitelist) appeared in a binding (R9).
    #[error("unsupported function in binding: {name}")]
    #[non_exhaustive]
    UnsupportedFunction {
        /// The function as written.
        name: String,
    },
    /// A referenced identifier was not in scope.
    #[error("unknown identifier: {name}")]
    #[non_exhaustive]
    UnknownIdent {
        /// The identifier as written.
        name: String,
    },
    /// An enumeration reference names a known enumeration or constant package by a path other
    /// than its canonical class path (`Foo.SimpleController.PD`, `SimpleController.PD`; issue
    /// #762). The reference is refused, never read by its last segment.
    #[error(
        "enumeration `{written}` is not a canonical class path; write `{canonical}.{}`",
        expected_member(canonical, member)
    )]
    #[non_exhaustive]
    NonCanonicalEnumeration {
        /// The class path as written, before the member.
        written: String,
        /// The canonical class path of the enumeration the last segment names.
        canonical: &'static str,
        /// The member as written after the class path.
        member: String,
    },
    /// A domain violation, e.g. `sqrt` of a negative value (R10.4) or integer overflow.
    #[error("domain error: {detail}")]
    #[non_exhaustive]
    DomainError {
        /// The rule that the operands break.
        detail: &'static str,
    },
    /// Division by zero in `div`/`mod`/`rem`.
    #[error("division by zero")]
    DivisionByZero,
    /// An operator or built-in was applied to an operand of the wrong type (no implicit coercion).
    #[error("type error: expected {expected}, found {found}")]
    #[non_exhaustive]
    TypeError {
        /// The operand type the operator/built-in required.
        expected: &'static str,
        /// The operand type actually supplied.
        found: &'static str,
    },
    /// `==` or `<>` was written between operands this crate does not compare for equality
    /// (issue #1186). The two accepted pairings are two Integers and two values of one
    /// enumeration type; this is every other one, decided by the kind of each operand's value
    /// at evaluation: a Boolean, a String or a Real on either side (a mixed Integer and Real
    /// pair included, and an Integer expression made Real by `/` or a function), an Integer
    /// beside an enumeration value, and two values of different enumeration types (issue #1192).
    ///
    /// CDL §7.7.1 gives Booleans `and`, `or`, `not` and `fill(..)` only, and Modelica forbids
    /// `==` and `<>` on Reals outside a function. Write a Boolean equality `a == b` as
    /// `(a and b) or (not a and not b)`, and a Real equality `x == v` as two orderings
    /// (`x >= v and x <= v`, which decides the same) or against a tolerance
    /// (`abs(x - v) <= tol`, which does not).
    #[error(
        "`{}` between {left} and {right} is not a CDL parameter expression: `==` and `<>` \
         compare two Integers, or two values of one enumeration type",
        equality_symbol(*op)
    )]
    #[non_exhaustive]
    UnsupportedEquality {
        /// The operator as written: [`BinOp::Eq`] or [`BinOp::Ne`].
        op: BinOp,
        /// The kind of the left operand's value: `Real`, `Integer`, `Boolean`, `String` or
        /// `Enumeration`. Between two values of different enumeration types each side is
        /// instead its type's canonical class path, from the model's own table (or a generic
        /// phrase for a class that table does not hold), so it is never document text.
        left: &'static str,
        /// The kind of the right operand's value, named as `left` is.
        right: &'static str,
    },
    /// Evaluation would spend more than [`MAX_EVAL_FUEL`] deterministic work units (one per AST
    /// node evaluated, one per array element constructed, read or reduced) — a resource-limit
    /// rejection for expressions that are small but quadratically expensive, such as nested
    /// comprehensions over large ranges. Counted in operations, never time, so the refusal is
    /// identical on every host.
    #[error(
        "expression too expensive: evaluation exceeds the supported work budget ({limit} units)"
    )]
    #[non_exhaustive]
    ExpressionTooExpensive {
        /// The budget that ran out: [`MAX_EVAL_FUEL`] for one evaluation, or the shared budget
        /// of an enclosing [`with_eval_budget`] call when that is what was exhausted.
        limit: u64,
    },
    /// An array construct would produce more elements than the engine will allocate — a
    /// resource-limit rejection, distinct from [`ExprError::DomainError`]. The count is checked
    /// before any allocation; `count` reports the requested element count (saturated at
    /// `u128::MAX` when even `u128` cannot hold it, e.g. `0:1e-300:1`).
    #[error("array too large: {count} elements exceed the supported maximum ({max})")]
    #[non_exhaustive]
    ArrayTooLarge {
        /// The element count the construct asked for.
        count: u128,
        /// The crate's element cap (2^20).
        max: usize,
    },
    /// An array or reduction with no usable elements: the `{}` literal (its element type is
    /// unknowable; fabricating a typed empty array would risk silent mistyping), an
    /// empty-source comprehension (its body never evaluates, so its element type is just as
    /// unknowable), and `min`/`max` over an empty array (no extremum exists — unlike `sum`,
    /// they have no identity element). Empty *ranges* are legal — their operands carry the
    /// type.
    #[error("empty array: no element type or no elements to reduce")]
    EmptyArray,
    /// An array built-in was asked about a dimension the value's shape does not have: a
    /// dimension index below 1, or a dimension of 2 or higher while every array is 1-D
    /// (2-D arrays are deferred).
    #[error("shape mismatch: {detail}")]
    #[non_exhaustive]
    ShapeMismatch {
        /// What does not fit the shape.
        detail: &'static str,
    },
    /// An array subscript outside the array's 1-based bounds — CDL/Modelica indexing is
    /// 1-based, so the valid subscripts are exactly `1..=size`. Every subscript of an empty
    /// array is out of bounds (`size` is 0). The check runs on the `i64` subscript itself,
    /// so `i64::MAX`/`i64::MIN` report here rather than wrapping or saturating.
    #[error("index out of bounds: subscript {index} is outside 1..={size}")]
    #[non_exhaustive]
    IndexOutOfBounds {
        /// The subscript value the expression supplied.
        index: i64,
        /// The element count of the indexed array.
        size: usize,
    },
    /// An array subscript that is not an Integer scalar. There is deliberately **no**
    /// coercion — `A[1.0]` is rejected, never floored: Modelica subscripts are
    /// Integer-typed, and coercing whole-valued Reals would invite the `0.999999…` rounding
    /// trap, where a computed subscript one ulp low floors to the wrong element.
    #[error("non-integer index: array subscripts must be Integer, found {found}")]
    #[non_exhaustive]
    NonIntegerIndex {
        /// The type of the value actually supplied as the subscript.
        found: &'static str,
    },
    /// Strict evaluation ([`eval_finite`]) produced a non-finite Real (`NaN`, `+inf` or `-inf`) at
    /// some node — a literal beyond `f64` range, an overflowing or zero-dividing operation, or a
    /// non-finite value read from scope. Raised at the producing node, so no later function
    /// (`integer`, `sign`, `min`/`max`, a comparison, …) can absorb it into a finite result.
    #[error("expression produced a non-finite Real ({value}); load-time values must be finite")]
    #[non_exhaustive]
    NonFinite {
        /// The offending value, rendered (`NaN`, `inf` or `-inf`).
        value: &'static str,
    },
}

/// Parse opaque CDL binding text into an [`ExprAst`], rejecting out-of-subset constructs (R9).
///
/// # Errors
/// Returns [`ExprError::Parse`] on malformed input and [`ExprError::UnsupportedFunction`] for a
/// function outside the §7.7.2 set (the still-deferred constructs — array slicing, matrix
/// syntax — are reported as parse errors). Returns [`ExprError::NestingTooDeep`] when guarded
/// parser entries or the completed AST exceed [`MAX_NESTING_DEPTH`], and
/// [`ExprError::ExpressionTooLarge`] before constructing more than [`MAX_EXPR_NODES`] nodes.
pub fn parse(text: &str) -> Result<ExprAst, ExprError> {
    parse_with_excerpts(text, |s| s.into(), |s| s.into())
}

/// Parse as [`parse()`], letting a diagnostic consumer excerpt names and literals before
/// they are formatted inside parse-error details. Neither callback changes a parsed token
/// or a name used for lookup. Debug quotations escape the returned text once.
///
/// # Errors
/// Returns the same typed errors as [`parse()`].
pub fn parse_with_excerpts(
    text: &str,
    name: fn(&str) -> alloc::borrow::Cow<'_, str>,
    literal: fn(&str) -> alloc::borrow::Cow<'_, str>,
) -> Result<ExprAst, ExprError> {
    parse::parse(text, name, literal)
}

/// Evaluate an [`ExprAst`] to a ground value against a [`Scope`]. Total: never panics, always
/// returns `Ok` or a typed [`ExprError`]; deterministic.
///
/// # Errors
/// Returns a typed [`ExprError`] on any evaluation failure (unknown identifier, type mismatch,
/// domain violation, or division by zero), including [`ExprError::NestingTooDeep`] when a
/// hand-built AST exceeds [`MAX_NESTING_DEPTH`]. Parse-produced ASTs are already within both
/// expression caps. Returns [`ExprError::ExpressionTooExpensive`] when evaluation would exceed
/// [`MAX_EVAL_FUEL`] work units; an evaluation nested inside another (a [`Scope`] that itself
/// evaluates) draws on the enclosing budget.
pub fn eval(ast: &ExprAst, scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    if nesting_depth(ast) > MAX_NESTING_DEPTH {
        return Err(ExprError::NestingTooDeep {
            limit: MAX_NESTING_DEPTH,
        });
    }
    fuel::metered(|| eval::eval(ast, scope))
}

/// Convenience for the flattener: [`parse()`] then [`eval()`] in one shot.
///
/// # Errors
/// Returns a typed [`ExprError`] on parse or evaluation failure, including the depth and node
/// limits documented by [`parse()`] and [`eval()`].
pub fn eval_str(text: &str, scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    eval(&parse(text)?, scope)
}

/// Strict-finite [`eval()`] for load-time grounding: identical semantics, except that any node
/// whose result is, or contains, a non-finite Real refuses with [`ExprError::NonFinite`].
///
/// Every node — literals, scope reads, operators, built-in calls, array constructs and each
/// comprehension body evaluation — is checked as it is produced, so a non-finite intermediate can
/// never be absorbed into a finite result (`integer(1/0)`, `sign(0/0)`, `min(1/0, 3)`,
/// `x > 0` with `x = NaN`). `Modelica.Constants.inf` is `f64::MAX` and stays legal; arithmetic
/// that overflows it (`inf*2`) refuses. [`eval()`] itself is unchanged.
///
/// # Errors
/// Every error [`eval()`] returns, plus [`ExprError::NonFinite`].
pub fn eval_finite(ast: &ExprAst, scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    eval(ast, &eval_strict::FiniteScope { inner: scope })
}

/// [`parse()`] then [`eval_finite()`] in one shot.
///
/// # Errors
/// Every error [`parse()`] and [`eval_finite()`] return.
pub fn eval_str_finite(text: &str, scope: &dyn Scope) -> Result<EvalResult, ExprError> {
    eval_finite(&parse(text)?, scope)
}

/// Return the nesting depth of an expression tree, with a leaf at depth one.
///
/// Every child sits one level below its parent, except the left operand of a
/// [`ExprAst::Binary`] that is itself a `Binary`: that operand continues a left-associative
/// chain and sits at its parent's level. The parser builds `a+b+c+…`, `a*b*c*…`, `a and b and …`
/// and `a or b or …` left-deep, so a chain of any length has the depth of its deepest operand plus
/// one, and only true nesting — parentheses on the right of an operator, unary signs, calls,
/// arrays, ranges, subscripts and comprehensions — adds levels. The evaluator walks such a left
/// spine iteratively, so this metric bounds its recursion; a chain's length is bounded by
/// [`MAX_EXPR_NODES`] at parse and by the fuel budget at evaluation instead (issue #371).
///
/// This walk is iterative so checking an untrusted hand-built tree does not itself recurse.
#[must_use]
pub fn nesting_depth(ast: &ExprAst) -> usize {
    let mut maximum = 0;
    let mut work = vec![(ast, 1)];
    while let Some((node, depth)) = work.pop() {
        maximum = maximum.max(depth);
        match node {
            ExprAst::Unary(_, child) => work.push((child, depth + 1)),
            ExprAst::Binary(_, left, right) => {
                let left_depth = if matches!(**left, ExprAst::Binary(..)) {
                    depth
                } else {
                    depth + 1
                };
                work.push((left, left_depth));
                work.push((right, depth + 1));
            }
            ExprAst::Call(_, args) | ExprAst::ArrayLit(args) => {
                work.extend(args.iter().map(|child| (child, depth + 1)));
            }
            ExprAst::Range { start, step, stop } => {
                work.push((start, depth + 1));
                if let Some(step) = step {
                    work.push((step, depth + 1));
                }
                work.push((stop, depth + 1));
            }
            ExprAst::Index { base, indices } => {
                work.push((base, depth + 1));
                work.extend(indices.iter().map(|child| (child, depth + 1)));
            }
            ExprAst::Comprehension { body, iters } => {
                work.push((body, depth + 1));
                work.extend(iters.iter().map(|(_, child)| (child, depth + 1)));
            }
            ExprAst::Real(_)
            | ExprAst::Int(_)
            | ExprAst::Bool(_)
            | ExprAst::Str(_)
            | ExprAst::Ident(_)
            | ExprAst::Const(_)
            | ExprAst::EnumRef(_) => {}
        }
    }
    maximum
}
