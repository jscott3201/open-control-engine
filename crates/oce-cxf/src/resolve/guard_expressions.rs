//! The expression language of a conditional guard (CDL §7.7.4), and its load-time decision.
//!
//! CDL §7.7.4 removes an instance of a block, an input or an output with an `if` clause, and
//! leaves the form of the condition to Modelica: a scalar Boolean parameter expression. CDL
//! §7.7.1 limits the expressions a parameter takes: for Booleans `and`, `or`, `not` and
//! `fill(..)`; for Reals and Integers the basic arithmetic, the relations `> >= < <= == <>` and
//! the functions of Table 7.2, whose array functions take the arrays of CDL's array section
//! (`{…}`, ranges, iterators). The published text prints the arithmetic as `+, -, *, -`; the
//! specification's source lists `/` last, and the engine reads division as intended. A guard
//! is parsed and evaluated by the engine's parameter evaluator,
//! `oce-expr`, the one every parameter binding uses, over the owner's grounded parameters and
//! constants, and is decided when it evaluates to a Boolean scalar (issue #1156; before it only
//! a Boolean parameter, its negation, `and`/`or` of those and an enumeration comparison written
//! `parameter == literal` were decided).
//!
//! That evaluator reads exactly two forms the §7.7.1 text does not list, and so a guard does too:
//! - `==` and `<>` between two values of one enumeration type, which the guards of the
//!   reference G36 library use;
//! - the bare names `pi`, `eps`, `small` and `inf`, which hide a parameter of the same name
//!   (issue #1184).
//!
//! It refuses `==` and `<>` on every other pair of operands but two Integers (issue #1186, after
//! a corpus check found no document using one): a Boolean or a String on either side, legal
//! Modelica that §7.7.1 does not give a Boolean or a String parameter; and a Real on either side,
//! which §7.7.1 lists among the relations but Modelica, whose expressions CDL limits, forbids
//! outside a function. The rule is `oce-expr`'s, by the kind of each operand's value when it is
//! evaluated (`n / 2 == 1` compares a Real), so a binding and a guard read one language; this
//! module adds no check of its own for it.
//!
//! A guard outside that language is refused with a typed diagnostic, never decided:
//! - a guard that does not parse is `conditional-guard-unsupported`: an `if` expression, a
//!   function outside Table 7.2 (`exp`, `der`, `pre`, …), or text past the parser's depth,
//!   node or work bounds;
//! - a bare name the owner's scope does not ground is `conditional-guard-unknown-parameter`,
//!   raised once per occurrence (the refusal list is sorted like every other): a connector,
//!   `time`, or a name the owner does not declare is an unknown parameter, and a parameter the
//!   owner declares with no scalar value at load (an array, one with no value, one that did not
//!   ground) is named as that; a guard reads no class default, so a member a leaf leaves to its
//!   default, or a class parameter the document never lists, is an unknown parameter; a
//!   comprehension's iterator is bound inside its body;
//! - a dotted name is read as an enumeration literal, as the parameter path reads one: not fully
//!   qualified or not a member is `unknown-enum-literal`, a non-canonical or unknown G36 class
//!   path is `unknown-enum-type`, and any other dotted name, such as another block's connector
//!   or parameter (`blk.y`), is `conditional-guard-unsupported`, naming it;
//! - `==` or `<>` between values of two different enumeration types is
//!   `conditional-guard-unsupported` (the evaluator alone would answer `false`);
//! - a guard that evaluates to anything but a Boolean scalar, or fails to evaluate (a domain
//!   error, an Integer overflow, a non-finite intermediate, the document's work budget, or `==`
//!   or `<>` on a Boolean, String or Real operand, the reason naming the operator and both
//!   operand kinds), is `conditional-guard-unsupported`.
//!
//! The bounds are the parameter evaluator's: the source is charged to the document's work budget
//! per UTF-8 byte before it is read, the parse refuses nesting past
//! [`oce_expr::MAX_NESTING_DEPTH`] and trees past [`oce_expr::MAX_EXPR_NODES`] nodes, and the
//! evaluation draws on the same budget. The checks below walk the parsed tree once, along a long
//! left-associative chain iteratively, so their stack depth is the parser's nesting bound.

use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_expr::{BinOp, EvalResult, ExprAst};
use oce_model::{
    EnumClassId, Value, enum_class_id, enum_member_ordinal, enumeration_spelling_hint,
};

use crate::dto::Node;
use crate::ground::non_canonical_enumeration_message;
use crate::resolve::ResolverDiagnostics;

use super::specialize::CompleteScope;

/// Decide one conditional node's guard against its owner's scope: `Some(active)`, or `None`
/// after refusing it with a typed diagnostic on the node.
pub(super) fn evaluate_guard(
    node: &Node,
    scope: &CompleteScope<'_>,
    diags: &mut ResolverDiagnostics,
) -> Option<bool> {
    let subject: Arc<str> = Arc::from(node.id.as_str());
    let Some(expr) = node.cond_expr.as_deref() else {
        diags.push(
            Diagnostic::error(
                DiagCode::ConditionalGuardUnsupported,
                "conditional node is missing S231:conditionalExpression",
            )
            .with_subject(subject),
        );
        return None;
    };
    let ast = match crate::ground::parse_prepared(expr, normalize_guard_expr) {
        Ok(ast) => ast,
        Err(e) => {
            diags.push(
                Diagnostic::error(
                    DiagCode::ConditionalGuardUnsupported,
                    format!("conditional guard did not parse: {e}"),
                )
                .with_subject(subject),
            );
            return None;
        }
    };
    let mut check = GuardCheck {
        scope,
        subject: &subject,
        diags,
        iterators: Vec::new(),
        accepted: true,
    };
    check.visit(&ast);
    if !check.accepted {
        return None;
    }
    let refusal = match crate::ground::evaluate_parsed_finite(&ast, scope) {
        Ok(EvalResult::Scalar(Value::Boolean(value))) => return Some(value),
        Ok(EvalResult::Scalar(value)) => format!(
            "conditional guard evaluated to {}, not a Boolean",
            scalar_kind(&value)
        ),
        Ok(_) => "conditional guard evaluated to an array, not a Boolean".to_owned(),
        Err(e) => format!("conditional guard failed to evaluate: {e}"),
    };
    diags.push(
        Diagnostic::error(DiagCode::ConditionalGuardUnsupported, refusal).with_subject(subject),
    );
    None
}

/// The kind of a non-Boolean guard value, with its article, for the refusal.
fn scalar_kind(value: &Value) -> &'static str {
    match value {
        Value::Real(_) => "a Real",
        Value::Integer(_) => "an Integer",
        Value::Boolean(_) => "a Boolean",
        Value::String(_) => "a String",
        Value::Enum { .. } => "an enumeration value",
    }
}

/// Spell the C-style `!` and `!=` some profiles write as Modelica's `not` and `<>`, outside
/// string literals: a guard may still write a String (no operator reads one since issue #1186,
/// so such a guard is refused by evaluation), and a `!` inside one is text. A `\` inside a
/// literal escapes the character after it, as the lexer reads it, so `\"` does not end it.
pub(super) fn normalize_guard_expr(expr: &str) -> String {
    let mut out = String::with_capacity(expr.len());
    let mut chars = expr.chars().peekable();
    let mut in_string = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            match ch {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
        } else if ch == '!' {
            if chars.peek() == Some(&'=') {
                chars.next();
                out.push_str("<>");
            } else {
                // A word written against the `!` (`a and!b`) must not run into `not`.
                if out
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    out.push(' ');
                }
                out.push_str("not ");
            }
        } else {
            in_string = ch == '"';
            out.push(ch);
        }
    }
    out
}

/// The checks a parsed guard passes before it is evaluated: every name it reads is in the
/// owner's scope, every enumeration literal names a member of a canonical class, and no `==` or
/// `<>` compares two enumeration types. Every refusal is raised, so one guard can report each of
/// thousands of operands while the import's list holds them (issue #711).
struct GuardCheck<'a, 'd> {
    scope: &'a CompleteScope<'a>,
    subject: &'a Arc<str>,
    diags: &'d mut ResolverDiagnostics,
    /// The comprehension iterators bound around the node being visited, innermost last.
    iterators: Vec<Arc<str>>,
    /// Whether every check so far passed.
    accepted: bool,
}

impl GuardCheck<'_, '_> {
    /// Check one subtree, in source order.
    fn visit(&mut self, ast: &ExprAst) {
        match ast {
            ExprAst::Ident(name) => {
                if !self.iterators.contains(name)
                    && oce_expr::Scope::lookup(self.scope, name).is_none()
                {
                    self.unknown_name(name);
                }
            }
            ExprAst::EnumRef(reference) => {
                self.enum_literal(reference);
            }
            ExprAst::Real(_)
            | ExprAst::Int(_)
            | ExprAst::Bool(_)
            | ExprAst::Str(_)
            | ExprAst::Const(_) => {}
            ExprAst::Unary(_, inner) => self.visit(inner),
            ExprAst::Binary(..) => self.chain(ast),
            ExprAst::Call(_, args) | ExprAst::ArrayLit(args) => {
                for arg in args {
                    self.visit(arg);
                }
            }
            ExprAst::Range { start, step, stop } => {
                self.visit(start);
                if let Some(step) = step {
                    self.visit(step);
                }
                self.visit(stop);
            }
            ExprAst::Index { base, indices } => {
                self.visit(base);
                for index in indices {
                    self.visit(index);
                }
            }
            ExprAst::Comprehension { body, iters } => {
                // The source reads the enclosing names; the iterator is bound in the body only.
                // A comprehension of several iterators is refused by evaluation before it reads a
                // name, so its names are left to that refusal.
                let [(name, source)] = iters.as_slice() else {
                    return;
                };
                self.visit(source);
                self.iterators.push(Arc::clone(name));
                self.visit(body);
                self.iterators.pop();
            }
            // `ExprAst` is non-exhaustive across the crate boundary: a later form is decided by
            // evaluation, which refuses what it cannot evaluate.
            _ => {}
        }
    }

    /// Check a binary node and the left-associative chain under it. The left spine is walked
    /// iteratively (a chain of thousands of operands is no nesting), and operands are still
    /// checked in source order: the leftmost first, then each right operand.
    fn chain(&mut self, ast: &ExprAst) {
        let mut spine: Vec<&ExprAst> = Vec::new();
        let mut leftmost = ast;
        while let ExprAst::Binary(_, left, _) = leftmost {
            spine.push(leftmost);
            leftmost = left;
        }
        self.visit(leftmost);
        for node in spine.into_iter().rev() {
            if let ExprAst::Binary(op, left, right) = node {
                self.visit(right);
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    self.same_enumeration(left, right);
                }
            }
        }
    }

    /// Refuse `==` or `<>` between values of two different enumeration types. Only a name or a
    /// literal has an enumeration type; no operator or function yields one.
    fn same_enumeration(&mut self, left: &ExprAst, right: &ExprAst) {
        if let (Some(left), Some(right)) = (self.enumeration_of(left), self.enumeration_of(right))
            && left != right
        {
            self.unsupported("guard compares values of two different enumeration types");
        }
    }

    /// The enumeration type of a name or a literal, `None` for any other operand or for one
    /// already refused.
    fn enumeration_of(&self, ast: &ExprAst) -> Option<EnumClassId> {
        match ast {
            ExprAst::Ident(name) if !self.iterators.contains(name) => {
                match self.scope.value(name) {
                    Some(Value::Enum { class, .. }) => Some(*class),
                    _ => None,
                }
            }
            ExprAst::EnumRef(reference) => reference
                .rsplit_once('.')
                .and_then(|(class_path, _)| enum_class_id(class_path)),
            _ => None,
        }
    }

    /// Check one enumeration literal as the parameter path checks one (issue #762): fully
    /// qualified, under a canonical class path, and a member of that class.
    fn enum_literal(&mut self, reference: &str) {
        let subject = self.subject;
        let Some((class_path, literal)) = reference.rsplit_once('.') else {
            self.diags.raise(|| {
                Diagnostic::error(
                    DiagCode::UnknownEnumLiteral,
                    format!(
                        "G36 enum literal `{}` is not fully qualified",
                        crate::excerpt::quoted(reference)
                    ),
                )
                .with_subject(Arc::clone(subject))
            });
            self.accepted = false;
            return;
        };
        let Some(class) = enum_class_id(class_path) else {
            // A literal names its enumeration by the canonical class path only: one whose last
            // segment names a known enumeration is refused naming that path.
            let refusal = if let Some(row) = enumeration_spelling_hint(class_path) {
                let expected = format!(
                    "{}.{}",
                    row.qualified_path,
                    oce_expr::expected_member(row.qualified_path, literal)
                );
                Diagnostic::error(
                    DiagCode::UnknownEnumType,
                    non_canonical_enumeration_message(class_path, &expected),
                )
            } else if oce_model::is_g36_type_path(class_path) {
                Diagnostic::error(
                    DiagCode::UnknownEnumType,
                    format!(
                        "unsupported guard enum type `{}`",
                        oce_diag::quoted_identifier(class_path)
                    ),
                )
            } else {
                // Any other dotted name: often another block's connector or parameter, which a
                // guard cannot read, or a misspelt enumeration path.
                Diagnostic::error(
                    DiagCode::ConditionalGuardUnsupported,
                    format!(
                        "conditional guard reads `{}`, which is neither a bare name of its \
                         owner's parameters nor a literal of a known enumeration type",
                        oce_diag::quoted_identifier(reference)
                    ),
                )
            };
            self.diags
                .raise(|| refusal.with_subject(Arc::clone(subject)));
            self.accepted = false;
            return;
        };
        if enum_member_ordinal(class, literal).is_none() {
            self.diags.raise(|| {
                Diagnostic::error(
                    DiagCode::UnknownEnumLiteral,
                    format!(
                        "unknown guard enum literal `{}`",
                        oce_diag::quoted_identifier(reference)
                    ),
                )
                .with_subject(Arc::clone(subject))
            });
            self.accepted = false;
        }
    }

    /// Refuse a name the owner's scope does not ground, saying whether the owner declares it.
    /// Raised, so once the list has ended an operand costs a count (issue #711): one guard can
    /// hold thousands of operands, each a few bytes, and each refusal names the subject's `@id`.
    fn unknown_name(&mut self, name: &str) {
        if self.scope.declares(name) {
            let subject = self.subject;
            self.diags.raise(|| {
                Diagnostic::error(
                    DiagCode::ConditionalGuardUnknownParameter,
                    format!(
                        "conditional guard references parameter `{}`, which has no scalar value \
                         at load (an array, a declaration with no value, or one that did not \
                         ground)",
                        oce_diag::quoted_identifier(name)
                    ),
                )
                .with_subject(Arc::clone(subject))
            });
        } else {
            unknown_param(self.subject, name, self.diags);
        }
        self.accepted = false;
    }

    /// Refuse the guard as outside the language; raised for the reason [`Self::unknown_name`] is.
    fn unsupported(&mut self, message: &str) {
        let subject = self.subject;
        self.diags.raise(|| {
            Diagnostic::error(DiagCode::ConditionalGuardUnsupported, message)
                .with_subject(Arc::clone(subject))
        });
        self.accepted = false;
    }
}

/// Raise the refusal of a guard operand naming no parameter of the owner, on the conditional
/// subject.
pub(super) fn unknown_param(subject: &Arc<str>, name: &str, diags: &mut ResolverDiagnostics) {
    diags.raise(|| {
        Diagnostic::error(
            DiagCode::ConditionalGuardUnknownParameter,
            format!(
                "conditional guard references unknown parameter `{}`",
                oce_diag::quoted_identifier(name)
            ),
        )
        .with_subject(Arc::clone(subject))
    });
}
