//! Connector §7.4.1 attribute parsing.

use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{Attrs, IntAttrs, RealAttrs, Value, ValueType};

use crate::dto::{CxfValue, Node};
use crate::ground::ground_value;
use crate::scope_chain::ParamScope;
use oce_diag::DiagnosticList;

/// Where the findings of a connector's attributes go: the import's [`DiagnosticList`], or a
/// `Vec` that records every finding of one read so a caller that reads the same node again can
/// replay them in order without reading it again (issue #750).
pub(super) trait Findings {
    /// Raise the finding `build` makes; a sink that would not keep it need not build it.
    fn raise(&mut self, build: impl FnOnce() -> Diagnostic);
}

impl Findings for DiagnosticList {
    fn raise(&mut self, build: impl FnOnce() -> Diagnostic) {
        DiagnosticList::raise(self, build);
    }
}

/// A sink that counts findings and builds none: for a reading made once the import's list has
/// ended, when every finding raised again will only be counted.
#[derive(Default)]
pub(super) struct FindingCount(pub(super) usize);

impl Findings for FindingCount {
    fn raise(&mut self, _build: impl FnOnce() -> Diagnostic) {
        self.0 += 1;
    }
}

impl Findings for Vec<Diagnostic> {
    fn raise(&mut self, build: impl FnOnce() -> Diagnostic) {
        self.push(build());
    }
}

/// Parse a connector node's declared §7.4.1 attributes
/// (`unit`/`quantity`/`displayUnit`/`min`/`max`/`nominal`) into the `Attrs` variant matching its
/// [`ValueType`] (doc 02 §3.3). `Real` carries unit/quantity/displayUnit, numeric bounds and
/// `nominal`; `Integer` carries only integer bounds, so a declared term or `nominal` is a
/// `malformed-document` error; `Boolean`/`String`/`Enum` carry none (the type system forbids it),
/// so a declared one is a `malformed-document` error, never silently dropped. A Real connector's
/// term is held to its shape ([`super::term_shape`]), and its `unit` or `displayUnit` written as an
/// IRI node the closed unit table does not map is refused as `non-subset-construct` (issue #631).
///
/// `nominal` grounds like a bound (issue #379): it reaches the deep gate, which refuses a
/// non-finite one (`non-finite-bound`), and export round-trips it. It is still excluded from
/// §7.10 unification (R13.4) and never read on the tick. `unbounded` is not parsed.
///
/// Every finding is raised into `diags`: the import's list, where once the list has ended a
/// finding costs a count and copies nothing (issue #711), or a node's own record of its findings
/// ([`Findings`]). A boundary output wired from many boundary inputs is read once for all its
/// pass-through pairs and its findings replayed for each (issue #750).
pub(super) fn connector_attrs(node: &Node, vt: ValueType, diags: &mut impl Findings) -> Attrs {
    let subject = node.id.as_str();
    match vt {
        ValueType::Real => Attrs::Real(RealAttrs {
            quantity: term_attr(node.quantity.as_ref(), "quantity", subject, diags),
            unit: unit_attr(node.unit.as_ref(), "unit", subject, diags),
            display_unit: unit_attr(node.display_unit.as_ref(), "displayUnit", subject, diags),
            min: real_connector_number(node.min.as_ref(), "min", subject, diags),
            max: real_connector_number(node.max.as_ref(), "max", subject, diags),
            nominal: real_connector_number(node.nominal.as_ref(), "nominal", subject, diags),
            unbounded: None,
        }),
        ValueType::Integer => {
            // CDL §7.4.1.2 gives an Integer only `min` and `max`, so a declared term is a malformed
            // model, refused whatever its shape, as on a Boolean connector (owner ruling of
            // 2026-11-12, GitHub #602); before, a well-shaped one was dropped without a word.
            if declares_term(node) {
                diags.raise(|| term_on_integer(subject));
            }
            refuse_nominal(node, "an Integer", subject, diags);
            Attrs::Integer(IntAttrs {
                min: int_connector_bound(node.min.as_ref(), "min", subject, diags),
                max: int_connector_bound(node.max.as_ref(), "max", subject, diags),
            })
        }
        // Boolean / String / Enumeration carry no §7.4.1 attributes (CDL §7.4.1.3–.5). A declared
        // attribute on such a connector is a malformed model — surface it, never silently drop it.
        other => {
            if declares_term(node) || node.min.is_some() || node.max.is_some() {
                diags.raise(|| attribute_on_typeless(other, subject));
            }
            refuse_nominal(node, &format!("a {other:?}"), subject, diags);
            Attrs::default_for(other)
        }
    }
}

/// Whether `node` declares a §7.4.1 term: a `unit`, a `quantity` or a `displayUnit`.
fn declares_term(node: &Node) -> bool {
    node.unit.is_some() || node.quantity.is_some() || node.display_unit.is_some()
}

/// The refusal of a term on the Integer connector `subject`.
fn term_on_integer(subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "§7.4.1 term (unit/quantity/displayUnit) declared on an Integer connector, which permits \
         only min and max",
    )
    .with_subject(subject.to_owned())
}

/// The refusal of a §7.4.1 attribute on the connector `subject` of the type `other`, which
/// permits none (Boolean, String, an enumeration).
fn attribute_on_typeless(other: ValueType, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "§7.4.1 attribute (unit/quantity/displayUnit/min/max) declared on a {other:?} \
             connector, which permits none"
        ),
    )
    .with_subject(subject.to_owned())
}

/// Hold the §7.4.1 terms of a nested composite's own boundary port to what every other role's
/// are held to (issue #651; owner ruling of 2026-11-28), and return its `unit` and `quantity` as
/// the §7.10 comparison reads them: the lexical term, or `None` where the term is absent or
/// refused.
///
/// Lowering erases such a port, so nothing else reads its node. Only the three terms are read
/// here: on a Real port each is held to its shape ([`super::term_shape`]) and a `unit` or
/// `displayUnit` IRI node the closed unit table does not map is refused, exactly as
/// [`connector_attrs`] refuses them; on an Integer port, or one of a type that permits no
/// attribute, a declared term is refused for being there, once. `value_type` is `None` when the
/// port's type cannot be derived, which is not this rule's to report: the terms are then held to
/// their shape alone. The port's `min`, `max` and `nominal` are not read.
///
/// Work is a fixed number of comparisons a term; a refusal quotes at most an excerpt of it.
pub(super) fn nested_boundary_terms<'n>(
    node: &'n Node,
    value_type: Option<ValueType>,
    diags: &mut impl Findings,
) -> (Option<&'n str>, Option<&'n str>) {
    let subject = node.id.as_str();
    match value_type {
        Some(ValueType::Real) | None => {
            let mut read = |term: Option<&'n crate::dto::TermAttr>, which: &str, unit: bool| {
                let term = term?;
                if refuse_term(term, which, subject, diags) {
                    return None;
                }
                if unit && let Some(found) = super::term_shape::unmapped_unit(term) {
                    diags.raise(|| {
                        Diagnostic::error(
                            DiagCode::NonSubsetConstruct,
                            format!("S231:{which} is {found}"),
                        )
                        .with_subject(subject.to_owned())
                    });
                    return None;
                }
                term.as_term()
            };
            let quantity = read(node.quantity.as_ref(), "quantity", false);
            let unit = read(node.unit.as_ref(), "unit", true);
            read(node.display_unit.as_ref(), "displayUnit", true);
            (unit, quantity)
        }
        Some(ValueType::Integer) => {
            if declares_term(node) {
                diags.raise(|| term_on_integer(subject));
            }
            (None, None)
        }
        Some(other) => {
            if declares_term(node) {
                diags.raise(|| attribute_on_typeless(other, subject));
            }
            (None, None)
        }
    }
}

/// Refuse a declared `S231:nominal` on a non-Real connector: CDL gives only Real a nominal
/// (§7.4.1), so it is a `malformed-document` error rather than an attribute silently dropped.
fn refuse_nominal(node: &Node, kind: &str, subject: &str, diags: &mut impl Findings) {
    if node.nominal.is_some() {
        diags.raise(|| {
            Diagnostic::error(
                DiagCode::MalformedDocument,
                format!("§7.4.1 attribute nominal declared on {kind} connector; only Real has one"),
            )
            .with_subject(subject.to_owned())
        });
    }
}

/// Read one term of a Real connector, refusing one of the wrong shape ([`super::term_shape`]).
fn term_attr(
    t: Option<&crate::dto::TermAttr>,
    which: &str,
    subject: &str,
    diags: &mut impl Findings,
) -> Option<Arc<str>> {
    let term = t?;
    if refuse_term(term, which, subject, diags) {
        return None;
    }
    term.as_term().map(Arc::from)
}

/// Read the `unit` or `displayUnit` of a Real connector: [`term_attr`], and an IRI node the
/// closed unit table does not map refused as outside the subset (issue #631; design note
/// `docs/design/unit-spellings.md`, decision 2). A mapped IRI node never reaches here as one: the
/// expansion pass replaced it by its unit string.
fn unit_attr(
    t: Option<&crate::dto::TermAttr>,
    which: &str,
    subject: &str,
    diags: &mut impl Findings,
) -> Option<Arc<str>> {
    let term = t?;
    if refuse_term(term, which, subject, diags) {
        return None;
    }
    if let Some(found) = super::term_shape::unmapped_unit(term) {
        diags.raise(|| {
            Diagnostic::error(
                DiagCode::NonSubsetConstruct,
                format!("S231:{which} is {found}"),
            )
            .with_subject(subject.to_owned())
        });
        return None;
    }
    term.as_term().map(Arc::from)
}

/// Refuse `term` if it has the wrong shape ([`super::term_shape`]); returns whether it did.
fn refuse_term(
    term: &crate::dto::TermAttr,
    which: &str,
    subject: &str,
    diags: &mut impl Findings,
) -> bool {
    let Some(found) = super::term_shape::problem(term) else {
        return false;
    };
    diags.raise(|| {
        Diagnostic::error(
            DiagCode::MalformedDocument,
            format!("S231:{which} is {found} — malformed term"),
        )
        .with_subject(subject.to_owned())
    });
    true
}

/// Ground one numeric Real attribute — a `min`/`max` bound or the `nominal` — against an empty
/// scope. A failure names the attribute's role: a bound for `min`/`max`, and for `nominal` (which
/// bounds nothing) the attribute itself.
fn real_connector_number(
    v: Option<&CxfValue>,
    which: &str,
    subject: &str,
    diags: &mut impl Findings,
) -> Option<f64> {
    let v = v?;
    let role = if which == "nominal" {
        "attribute"
    } else {
        "bound"
    };
    match ground_value(v, &ParamScope::empty()) {
        Ok(Value::Real(r)) => Some(r),
        Ok(Value::Integer(i)) => Some(i as f64),
        Ok(_) => {
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!("S231:{which} on a Real connector did not ground to a number"),
                )
                .with_subject(subject.to_owned())
            });
            None
        }
        Err(e) => {
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::GroundingFailed,
                    format!("S231:{which} connector {role} failed to ground: {e}"),
                )
                .with_subject(subject.to_owned())
            });
            None
        }
    }
}

fn int_connector_bound(
    v: Option<&CxfValue>,
    which: &str,
    subject: &str,
    diags: &mut impl Findings,
) -> Option<i64> {
    let v = v?;
    match ground_value(v, &ParamScope::empty()) {
        Ok(Value::Integer(i)) => Some(i),
        Ok(_) => {
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!("S231:{which} on an Integer connector did not ground to an integer"),
                )
                .with_subject(subject.to_owned())
            });
            None
        }
        Err(e) => {
            diags.raise(|| {
                Diagnostic::error(
                    DiagCode::GroundingFailed,
                    format!("S231:{which} connector bound failed to ground: {e}"),
                )
                .with_subject(subject.to_owned())
            });
            None
        }
    }
}
