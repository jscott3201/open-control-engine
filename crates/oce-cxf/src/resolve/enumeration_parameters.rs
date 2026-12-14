//! Parameter nodes typed by an enumeration (issues #637, #762; G36 profile, issue #468).
//!
//! A parameter's `S231:isOfDataType` names an enumeration or constant package by its canonical
//! class path only (`oce_model::enumeration_class_by_iri`): `…#Buildings.Controls.OBC.CDL.Types.ZeroTime`
//! types the parameter, while `…#ZeroTime`, `…#Foo.ZeroTime`, `…#Modelica.Blocks.Types.ZeroTime`,
//! a CDL enumeration under `…ASHRAE.G36.Types.` or a typo in the package
//! (`…#Buildings.Controls.OBC.CDL.Typos.ZeroTime`) is refused `unknown-enum-type`, naming the
//! canonical path, on the parameter node. Before, a CDL enumeration was matched by its last
//! segment, and an IRI that matched nothing typed nothing, so the value loaded as written.
//!
//! A G36 enumeration's value is judged here, before grounding, with the profile's own codes
//! (`enum-integer-standin`, `unknown-enum-literal`, `type-mismatch`). A CDL enumeration's value is
//! judged once grounded (`real_parameters::hold_in_declared_type`): a value that is not a member
//! of the declared enumeration is `parameter-kind-mismatch`.

use std::collections::HashMap;
use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_expr::{EvalResult, Scope};
use oce_model::{
    EnumClassId, Value, enum_class_id, enum_member_ordinal, enumeration_class_by_iri,
    enumeration_spelling_hint, g36_enum_class_id, g36_integer_constant,
    is_g36_integer_constant_package, is_g36_type_path,
};

use crate::dto::{CxfValue, Node};
use crate::excerpt::quoted;
use crate::ground::non_canonical_enumeration_message;
use crate::resolve::ResolverDiagnostics;

const CDL_TYPES_PREFIX: &str = "Buildings.Controls.OBC.CDL.Types.";

/// One per resolution pass. The node and its value stay in the expanded graph.
/// Cache neither a scope-dependent answer nor a rendered diagnostic.
#[derive(Default)]
pub(crate) struct Preparations {
    expressions: HashMap<*const Node, Prepared>,
    #[cfg(test)]
    count: usize,
}

#[derive(Clone, Copy)]
enum Prepared {
    Accept,
    Reference(Option<usize>),
    Refuse(DiagCode, G36Refusal),
}

/// Exact, document-local keys shared by lowering and leaf scopes. The display
/// width only selects the fast path: no spelling is truncated or disallowed.
/// A bare value (even a quoted string without a dot) historically probes the
/// scope verbatim. Avoid hashing an arbitrarily long probe again for each owner.
#[derive(Debug, Default)]
pub(super) struct Names(HashMap<Arc<str>, usize>);

impl Names {
    /// Minted element names already belong to the table. Keep the same allocation
    /// even when a long probe first indexes an entire array of sibling rows.
    fn row_key(&mut self, name: &Arc<str>) -> Option<usize> {
        if name.len() <= oce_diag::IDENTIFIER_BYTES {
            return None;
        }
        let next = self.0.len();
        Some(*self.0.entry(Arc::clone(name)).or_insert(next))
    }

    pub(super) fn key(&mut self, name: &str) -> Option<usize> {
        if name.len() <= oce_diag::IDENTIFIER_BYTES {
            return None;
        }
        if let Some(&key) = self.0.get(name) {
            return Some(key);
        }
        let key = self.0.len();
        self.0.insert(Arc::from(name), key);
        Some(key)
    }
}

/// Projection of the leaf's growing table, including non-enums that shadow
/// earlier enums. Only built when there is a long bare reference to resolve.
#[derive(Default)]
pub(super) struct SiblingClasses {
    next: usize,
    classes: HashMap<usize, Option<EnumClassId>>,
}

impl SiblingClasses {
    pub(super) fn lookup(
        &mut self,
        names: &mut Names,
        key: usize,
        table: &crate::sibling_bindings::SiblingBindings,
    ) -> Option<EnumClassId> {
        while let Some((name, value)) = table.row(self.next) {
            if let Some(id) = names.row_key(name) {
                self.classes.insert(id, enum_class(value));
            }
            self.next += 1;
        }
        self.classes.get(&key).copied().flatten()
    }
}

pub(super) fn enum_class(value: &Value) -> Option<EnumClassId> {
    match value {
        Value::Enum { class, .. } => Some(*class),
        _ => None,
    }
}

/// Judge a parameter node's declared enumeration type, and a G36 enumeration's value, before
/// generic grounding (see the module documentation). Raises nothing for a parameter that
/// declares no type, a scalar type, a canonical CDL enumeration (its value is judged once
/// grounded) or a canonical G36 Integer constant package.
///
/// It runs once for each instance that lists the node, and a refusal quotes the node's value or
/// typing IRI, so each refusal is built only when `diags` lists it: once the list has ended, a
/// further listing counts its refusal and builds nothing (issue #799).
pub(super) fn validate_enumeration_parameter_value(
    node: &Node,
    value: &CxfValue,
    scope: &dyn Scope,
    preparations: &mut Preparations,
    names: &mut Names,
    long_lookup: impl FnOnce(&mut Names, usize) -> Option<EnumClassId>,
    diags: &mut ResolverDiagnostics,
) {
    let Some(type_iri) = node.is_of_data_type.as_ref().map(|iri| iri.id.as_str()) else {
        return;
    };
    if let Some(class) = g36_enum_class_id(type_iri) {
        let (decision, text) = match value {
            CxfValue::Expr(text) => {
                let prepared = *preparations
                    .expressions
                    .entry(std::ptr::from_ref(node))
                    .or_insert_with(|| {
                        #[cfg(test)]
                        {
                            preparations.count += 1;
                        }
                        prepare(class, text, names)
                    });
                (prepared, text.as_str())
            }
            CxfValue::Int(_) | CxfValue::Float(_) | CxfValue::Typed(_) => (
                Prepared::Refuse(DiagCode::EnumIntegerStandin, G36Refusal::NumericStandIn),
                "",
            ),
            CxfValue::Bool(_) | CxfValue::List(_) => (
                Prepared::Refuse(DiagCode::UnknownEnumLiteral, G36Refusal::NotALiteral),
                "",
            ),
        };
        let (code, refusal) = match decision {
            Prepared::Accept => return,
            Prepared::Refuse(code, refusal) => (code, refusal),
            Prepared::Reference(key) => {
                let actual = match key {
                    Some(key) => long_lookup(names, key),
                    None => match scope.lookup(text) {
                        Some(EvalResult::Scalar(value)) => enum_class(value),
                        _ => None,
                    },
                };
                match actual {
                    Some(actual) if actual == class => return,
                    Some(_) => (DiagCode::TypeMismatch, G36Refusal::ReferenceMismatch),
                    None => (DiagCode::UnknownEnumLiteral, G36Refusal::NotQualified),
                }
            }
        };
        diags.raise_borrowed(|| {
            (
                Diagnostic::error(code, refusal.text(text, type_iri)),
                node.id.as_str(),
            )
        });
    } else if enum_class_id(type_iri).is_some() || is_g36_integer_constant_package(type_iri) {
        // A canonical CDL enumeration (judged once grounded, `hold_in_declared_type`) or a
        // canonical G36 constant package (an Integer).
    } else if let Some(refusal) = non_canonical_enumeration_type(type_iri) {
        diags.raise_borrowed(|| (refusal.diagnostic(), node.id.as_str()));
    } else if is_g36_type_path(type_iri) {
        diags.raise_borrowed(|| {
            (
                Diagnostic::error(
                    DiagCode::UnknownEnumType,
                    format!(
                        "unknown G36 enum type `{}`",
                        oce_diag::quoted_identifier(type_iri)
                    ),
                ),
                node.id.as_str(),
            )
        });
    }
}

/// A typing IRI that names an enumeration or constant package by a path other than its
/// canonical class path, or an unknown class under the CDL `Types` package
/// ([`non_canonical_enumeration_type`]): what its refusal names, its message not yet built.
pub(super) enum NonCanonicalType<'a> {
    /// Another spelling of a known class: the written fragment and the class's canonical path.
    Spelling {
        fragment: &'a str,
        canonical: &'static str,
    },
    /// An unknown class under the CDL `Types` package: the written fragment.
    UnknownCdl { fragment: &'a str },
}

impl NonCanonicalType<'_> {
    /// The refusal, with no subject yet: `unknown-enum-type`, the written IRI quoted by its
    /// excerpt, made visible.
    pub(super) fn diagnostic(&self) -> Diagnostic {
        let message = match *self {
            NonCanonicalType::Spelling {
                fragment,
                canonical,
            } => non_canonical_enumeration_message(fragment, canonical),
            NonCanonicalType::UnknownCdl { fragment } => format!(
                "unknown CDL enumeration type `{}`; the CDL enumerations are {}",
                oce_diag::quoted_identifier(fragment),
                oce_model::enumeration_classes()
                    .iter()
                    .filter(|row| row.qualified_path.starts_with(CDL_TYPES_PREFIX))
                    .map(|row| row.qualified_path)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        Diagnostic::error(DiagCode::UnknownEnumType, message)
    }
}

/// Whether a typing IRI names an enumeration or constant package by a path other than its
/// canonical class path (`…#Foo.SimpleController`, `…#ZeroTime`,
/// `…#Buildings.Controls.OBC.CDL.Typos.ZeroTime`; issues #637, #762), or an unknown class under
/// the CDL `Types` package (`…#Buildings.Controls.OBC.CDL.Types.ZeroTim`), and what its refusal
/// names. `None` for any other IRI, a canonical one included. Allocates nothing: the refusal is
/// built by [`NonCanonicalType::diagnostic`].
pub(super) fn non_canonical_enumeration_type(type_iri: &str) -> Option<NonCanonicalType<'_>> {
    if enumeration_class_by_iri(type_iri).is_some() {
        return None;
    }
    let fragment = type_iri.rsplit(['#', '/']).next().unwrap_or(type_iri);
    match enumeration_spelling_hint(type_iri) {
        Some(row) => Some(NonCanonicalType::Spelling {
            fragment,
            canonical: row.qualified_path,
        }),
        None if fragment.starts_with(CDL_TYPES_PREFIX) => {
            Some(NonCanonicalType::UnknownCdl { fragment })
        }
        None => None,
    }
}

/// The message of a G36 enumeration value's refusal, not yet built: each quotes the value's text
/// or the typing IRI, so it is spelled only when a list takes it.
#[derive(Clone, Copy)]
enum G36Refusal {
    /// A numeric or typed-literal stand-in.
    NumericStandIn,
    /// A Boolean or a list.
    NotALiteral,
    /// A G36 integer constant written for the enumeration.
    IntegerConstant,
    /// A bare name that resolves to an enumeration value of another type.
    ReferenceMismatch,
    /// A bare name that resolves to no enumeration value.
    NotQualified,
    /// A qualified name whose class is no G36 enumeration.
    NotALiteralOf(DisplayAs),
    /// A literal of another G36 enumeration.
    LiteralMismatch(DisplayAs),
    /// No member of the declared enumeration.
    UnknownLiteral(DisplayAs),
}

impl G36Refusal {
    /// The message.
    fn text(&self, text: &str, type_iri: &str) -> String {
        match *self {
            G36Refusal::NumericStandIn => {
                "G36 enum parameters require canonical enum literals, not numeric stand-ins"
                    .to_owned()
            }
            G36Refusal::NotALiteral => {
                "G36 enum parameter value is not a canonical enum literal".to_owned()
            }
            G36Refusal::IntegerConstant => {
                "G36 integer constants cannot stand in for enum literals".to_owned()
            }
            G36Refusal::ReferenceMismatch => format!(
                "G36 enum parameter reference `{}` does not match declared type `{}`",
                oce_diag::quoted_identifier(text),
                oce_diag::quoted_identifier(type_iri)
            ),
            G36Refusal::NotQualified => {
                format!("G36 enum literal `{}` is not fully qualified", quoted(text))
            }
            G36Refusal::NotALiteralOf(display) => {
                format!(
                    "`{}` is not a literal of `{}`",
                    display.show(text),
                    oce_diag::quoted_identifier(type_iri)
                )
            }
            G36Refusal::LiteralMismatch(display) => {
                format!(
                    "G36 enum literal `{}` does not match declared type `{}`",
                    display.show(text),
                    oce_diag::quoted_identifier(type_iri)
                )
            }
            G36Refusal::UnknownLiteral(display) => {
                format!("unknown G36 enum literal `{}`", display.show(text))
            }
        }
    }
}

/// Only a qualified name is an identifier here. Other expressions (including a
/// quoted string containing a period) are displayed as literal text.
#[derive(Clone, Copy)]
enum DisplayAs {
    Identifier,
    Literal,
}

impl DisplayAs {
    fn show(self, text: &str) -> String {
        match self {
            Self::Identifier => oce_diag::quoted_identifier(text),
            Self::Literal => quoted(text),
        }
    }
}

fn display_as(text: &str) -> DisplayAs {
    if text.contains('.')
        && text.split('.').all(|part| {
            let mut bytes = part.bytes();
            bytes
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
                && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
    {
        DisplayAs::Identifier
    } else {
        DisplayAs::Literal
    }
}

/// Profile classification only. The actual expression parser charges its own source.
fn prepare(declared: EnumClassId, text: &str, names: &mut Names) -> Prepared {
    if g36_integer_constant(text).is_some() {
        return Prepared::Refuse(DiagCode::EnumIntegerStandin, G36Refusal::IntegerConstant);
    }
    let Some((class_path, literal)) = text.rsplit_once('.') else {
        return Prepared::Reference(names.key(text));
    };
    let Some(actual) = g36_enum_class_id(class_path) else {
        if class_path.trim() == class_path
            && enum_class_id(class_path).is_none()
            && enumeration_spelling_hint(class_path).is_some()
        {
            // Another spelling of a known enumeration's path (issue #762): grounding the value
            // refuses it once, `unknown-enum-type` naming the canonical path. A path with
            // whitespace around it keeps the profile's own refusal (`type-mismatch`), as before.
            return Prepared::Accept;
        }
        let code = if is_g36_type_path(class_path) {
            DiagCode::UnknownEnumType
        } else {
            DiagCode::TypeMismatch
        };
        return Prepared::Refuse(code, G36Refusal::NotALiteralOf(display_as(text)));
    };
    if actual != declared {
        return Prepared::Refuse(
            DiagCode::TypeMismatch,
            G36Refusal::LiteralMismatch(display_as(text)),
        );
    }
    if enum_member_ordinal(actual, literal).is_none() {
        return Prepared::Refuse(
            DiagCode::UnknownEnumLiteral,
            G36Refusal::UnknownLiteral(display_as(text)),
        );
    }
    Prepared::Accept
}

#[cfg(test)]
#[path = "enumeration_parameters_tests.rs"]
mod tests;
