//! Connector §7.4.1 attribute parsing.

use std::sync::Arc;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::{Attrs, IntAttrs, RealAttrs, Value, ValueType};

use crate::dto::{CxfValue, Node};
use crate::ground::ground_value;
use crate::resolve::ResolverDiagnostics;
use crate::scope_chain::ParamScope;

/// Where the findings of a connector's attributes go: the import's [`ResolverDiagnostics`], or a
/// `Vec` that records every finding of one read so a caller that reads the same node again can
/// replay them in order without reading it again (issue #750).
pub(super) trait Findings {
    fn grounding(
        &mut self,
        subject: &str,
        _error: &crate::ground::GroundErr,
        build: impl FnOnce() -> Diagnostic,
    ) {
        self.raise(subject, build);
    }
    /// Raise the finding `build` makes; a sink that would not keep it need not build it.
    fn raise(&mut self, subject: &str, build: impl FnOnce() -> Diagnostic);
}

impl Findings for ResolverDiagnostics {
    fn raise(&mut self, subject: &str, build: impl FnOnce() -> Diagnostic) {
        self.raise_on(subject, build);
    }
}

/// A sink that counts findings and builds none: for a reading made once the import's list has
/// ended, when every finding raised again will only be counted.
#[derive(Default)]
pub(super) struct FindingCount(pub(super) usize);

impl Findings for FindingCount {
    fn raise(&mut self, _subject: &str, _build: impl FnOnce() -> Diagnostic) {
        self.0 += 1;
    }
}

impl Findings for Vec<Diagnostic> {
    fn raise(&mut self, _subject: &str, build: impl FnOnce() -> Diagnostic) {
        // All findings in one recorded output reading use the pair's shared output IRI.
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
            quantity: term_attr(node.quantity.as_deref(), "quantity", subject, diags),
            unit: unit_attr(node.unit.as_deref(), "unit", subject, diags),
            display_unit: unit_attr(node.display_unit.as_deref(), "displayUnit", subject, diags),
            min: connector_number(node.min.as_deref(), "min", subject, Target::Real, diags),
            max: connector_number(node.max.as_deref(), "max", subject, Target::Real, diags),
            nominal: connector_number(
                node.nominal.as_deref(),
                "nominal",
                subject,
                Target::Real,
                diags,
            ),
            unbounded: None,
        }),
        ValueType::Integer => {
            // CDL §7.4.1.2 gives an Integer only `min` and `max`, so a declared term is a malformed
            // model, refused whatever its shape, as on a Boolean connector (owner ruling of
            // 2026-11-12, GitHub #602); before, a well-shaped one was dropped without a word.
            if declares_term(node) {
                diags.raise(subject, term_on_integer);
            }
            refuse_nominal(node, "an Integer", subject, diags);
            Attrs::Integer(IntAttrs {
                min: int_connector_bound(node.min.as_deref(), "min", subject, diags),
                max: int_connector_bound(node.max.as_deref(), "max", subject, diags),
            })
        }
        // Boolean / String / Enumeration carry no §7.4.1 attributes (CDL §7.4.1.3–.5). A declared
        // attribute on such a connector is a malformed model — surface it, never silently drop it.
        other => {
            if declares_term(node) || node.min.is_some() || node.max.is_some() {
                diags.raise(subject, || attribute_on_typeless(other));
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
fn term_on_integer() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "§7.4.1 term (unit/quantity/displayUnit) declared on an Integer connector, which permits \
         only min and max",
    )
}

/// The refusal of a §7.4.1 attribute on the connector `subject` of the type `other`, which
/// permits none (Boolean, String, an enumeration).
fn attribute_on_typeless(other: ValueType) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "§7.4.1 attribute (unit/quantity/displayUnit/min/max) declared on a {other:?} \
             connector, which permits none"
        ),
    )
}

/// A Real destination requires widening; an untyped connector checks only numeric shape.
enum Target {
    Real,
    Untyped,
}

/// Hold the §7.4.1 attributes of a connector whose type cannot be derived to their shape (issues
/// #651 and #831; owner rulings of 2026-11-28 and 2026-12-01), and return its `(unit, quantity)`
/// as the §7.10 comparison reads them: `None` where the term is absent or refused.
///
/// A nested composite's boundary port of a derivable type is read by [`connector_attrs`], as
/// every other role is. Lowering erases such a port, so nothing else reads its node, and
/// a port without a type is refused for that; what it declares beside is still read, as far as
/// its shape can be told without a type: each of `quantity`, `unit` and `displayUnit` is held to
/// its shape ([`super::term_shape`]), a `unit` or `displayUnit` IRI node the closed unit table
/// does not map is refused, exactly as on a Real connector, and each of `min`, `max` and
/// `nominal` must ground to a number, Real or Integer, as a bound of either type does.
///
/// Work is a fixed number of comparisons a term and one grounding a number; a refusal quotes at
/// most an excerpt of what it read.
pub(super) fn untyped_terms(
    node: &Node,
    diags: &mut impl Findings,
) -> (Option<Arc<str>>, Option<Arc<str>>) {
    let subject = node.id.as_str();
    let quantity = term_attr(node.quantity.as_deref(), "quantity", subject, diags);
    let unit = unit_attr(node.unit.as_deref(), "unit", subject, diags);
    unit_attr(node.display_unit.as_deref(), "displayUnit", subject, diags);
    connector_number(node.min.as_deref(), "min", subject, Target::Untyped, diags);
    connector_number(node.max.as_deref(), "max", subject, Target::Untyped, diags);
    connector_number(
        node.nominal.as_deref(),
        "nominal",
        subject,
        Target::Untyped,
        diags,
    );
    (unit, quantity)
}

/// Refuse a declared `S231:nominal` on a non-Real connector: CDL gives only Real a nominal
/// (§7.4.1), so it is a `malformed-document` error rather than an attribute silently dropped.
fn refuse_nominal(node: &Node, kind: &str, subject: &str, diags: &mut impl Findings) {
    if node.nominal.is_some() {
        diags.raise(subject, || {
            Diagnostic::error(
                DiagCode::MalformedDocument,
                format!("§7.4.1 attribute nominal declared on {kind} connector; only Real has one"),
            )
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
        diags.raise(subject, || {
            Diagnostic::error(
                DiagCode::NonSubsetConstruct,
                format!("S231:{which} is {found}"),
            )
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
    diags.raise(subject, || {
        Diagnostic::error(
            DiagCode::MalformedDocument,
            format!("S231:{which} is {found} — malformed term"),
        )
    });
    true
}

/// Ground one numeric attribute — a `min`/`max` bound or the `nominal` — of a Real connector, or
/// of one whose type cannot be derived, against an empty scope. A failure names the attribute's role: a bound for
/// `min`/`max`, and for `nominal` (which bounds nothing) the attribute itself.
fn connector_number(
    v: Option<&CxfValue>,
    which: &str,
    subject: &str,
    target: Target,
    diags: &mut impl Findings,
) -> Option<f64> {
    let v = v?;
    let kind = match target {
        Target::Real => "a Real connector",
        Target::Untyped => "a connector of no derivable type",
    };
    let role = if which == "nominal" {
        "attribute"
    } else {
        "bound"
    };
    match ground_value(v, &ParamScope::empty()) {
        Ok(Value::Real(r)) => Some(r),
        Ok(Value::Integer(_)) if matches!(target, Target::Untyped) => None,
        Ok(Value::Integer(i)) => oce_blocks::exact_real(i).or_else(|| {
            diags.raise(subject, || {
                Diagnostic::error(
                    DiagCode::GroundingFailed,
                    format!("S231:{which} on {kind}: Integer {i} exceeds 2^53 in magnitude"),
                )
            });
            None
        }),
        Ok(_) => {
            diags.raise(subject, || {
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!("S231:{which} on {kind} did not ground to a number"),
                )
            });
            None
        }
        Err(e) => {
            diags.grounding(subject, &e, || {
                Diagnostic::error(
                    DiagCode::GroundingFailed,
                    format!("S231:{which} connector {role} failed to ground: {e}"),
                )
            });
            None
        }
    }
}

#[test]
fn connector_bounds_share_the_parse_budget() {
    oce_expr::with_eval_budget(6, || {
        let mut diags = Vec::new();
        let value = CxfValue::Expr("1+2".to_owned());
        assert_eq!(
            int_connector_bound(Some(&value), "min", "p", &mut diags),
            Some(3)
        );
        assert_eq!(oce_expr::eval_fuel_remaining(), Some(0));
        assert!(connector_number(Some(&value), "max", "p", Target::Real, &mut diags).is_none());
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, DiagCode::GroundingFailed);
        assert!(diags[0].message.contains("too expensive"));
    });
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
            diags.raise(subject, || {
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!("S231:{which} on an Integer connector did not ground to an integer"),
                )
            });
            None
        }
        Err(e) => {
            diags.grounding(subject, &e, || {
                Diagnostic::error(
                    DiagCode::GroundingFailed,
                    format!("S231:{which} connector bound failed to ground: {e}"),
                )
            });
            None
        }
    }
}
