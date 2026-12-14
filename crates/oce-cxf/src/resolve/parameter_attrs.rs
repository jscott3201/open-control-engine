//! The shape check of a parameter's descriptive attributes (GitHub issue #559; owner rulings of
//! 2026-11-11).
//!
//! A parameter node may carry `S231:min`, `S231:max`, `S231:unit`, `S231:quantity` and
//! `S231:displayUnit`. The engine uses none of them for control, and before this check nothing
//! read them on a parameter, so a malformed one loaded unjudged: the list of a typed literal's
//! values, `["30", "http://www.w3.org/2001/XMLSchema#double"]`, among them. Each is now held to a
//! legal JSON-LD shape where the parameter is read, and a malformed one is refused with
//! `malformed-document`, subject the parameter node:
//!
//! - a **bound** (`min`, `max`) is one number, one typed literal (`{"@value": …, "@type": …}`) or
//!   one string. The string is the form modelica-json writes for a bound over other parameters or
//!   a constant expression (`"yMin"`, `"100*1e-15"`); it is not evaluated, because the bound is
//!   not used. A list and a boolean are refused: no bound is either.
//! - a **term** (`unit`, `quantity`, `displayUnit`) is held to the shape every term is, on a
//!   connector and a boundary too ([`super::term_shape`], GitHub #602): a string, a typed literal
//!   holding exactly `@value` and `@type`, or an IRI node holding exactly `@id`, carrying no
//!   CXF invisible character or surrounding whitespace. Integer and Boolean parameters
//!   permit no terms (issue #629). Anything else (a number, a boolean, a list,
//!   an object carrying both `@id` and `@value` or another key, a zero-width space or a tab in the
//!   term) is refused.
//! - **No string may be empty or whitespace-only** (owner ruling): not a bound or term written as
//!   a string, not a typed literal's `@value`, and not an IRI node's `@id` (the term's lexical
//!   form, [`crate::dto::TermAttr::as_term`]). Whitespace is Unicode `White_Space`, as
//!   [`str::trim`] reads it.
//!
//! - **A `unit` or `displayUnit` written as an IRI node** goes through the rule a connector's does
//!   (issue #631; design note `docs/design/unit-spellings.md`, decision 2): it is read through the
//!   closed unit table ([`crate::unit_iri`]), under any key that names the property
//!   (`qudt:hasUnit`, `S231:hasUnit` and `S231:hasDisplayUnit` among them), and one the table does
//!   not map is refused as `non-subset-construct`, subject the parameter node. `quantity` is not.
//!
//! JSON `null` reads as absent, as on a connector. The value of a well-shaped attribute is still
//! never used for control: it reaches no gate, no `ParamAttrs` field and no point.
//!
//! Not every malformed bound reaches this check. A bound whose JSON matches none of
//! [`crate::dto::CxfValue`]'s arms (an object that is not a typed literal with a string `@value`
//! and `@type`: `{}`, `{"@id": …}`, `{"@value": "30"}`, `{"@list": …}`, or a list holding one)
//! fails [`crate::parse_document`] for the whole document, as `CxfError::Json`, with no code and no
//! subject, wherever the parameter is, read or not. A term never does: `TermAttr` ends in a
//! catch-all arm, so every malformed term arrives here.
//!
//! The check runs at the two places a parameter is read: every parameter a leaf instance grounds
//! (its `hasParameter` and `hasConstant` lists and its classified `hasInstance` parameter members),
//! and every declaration of an active composite's own chain, in the lowering pass. Each parameter
//! node is checked once per resolve, however often it is read ([`CheckedParameters`]): two leaves
//! listing one node, one leaf listing it twice, or a declaration a leaf also lists. A node pruned
//! by a false conditional guard is not read and so not checked.

use std::collections::HashMap;

use oce_diag::{DiagCode, Diagnostic};
use oce_model::ValueType;

use super::term_shape::{self, BLANK_STRING, BLANK_VALUE, blank};
use crate::dto::{CxfValue, Node};
use crate::resolve::ResolverDiagnostics;

/// A shared node can bind members of different classes. Remember whether terms still need
/// checking against a stricter catalog type. No lexical form is rescanned on repeated reads.
#[derive(Debug, Default)]
pub(super) struct CheckedParameters {
    pending: HashMap<String, bool>,
    pub(super) names: super::enumeration_parameters::Names,
}

fn catalog_type(node: &Node, class: &str, name: &str) -> Option<ValueType> {
    if node.is_array != Some(true) {
        return oce_blocks::parameter_value_type(class, name);
    }
    let base = crate::arrays::strip_array_label(name);
    oce_blocks::class_parameters(class)?
        .into_iter()
        .find_map(|p| {
            let template = oce_blocks::ParamNameTemplate::parse(p.name);
            (template.rank() > 0 && template.base() == base).then_some(p.value_type)
        })
}

impl CheckedParameters {
    /// Refuse each malformed descriptive attribute of the parameter node `node`, read as
    /// `subject`, unless that node was already checked in this resolve.
    pub(super) fn refuse_malformed(
        &mut self,
        node: &Node,
        subject: &str,
        member: Option<(&str, &str)>,
        diags: &mut ResolverDiagnostics,
    ) {
        let forbids_terms = |ty| matches!(ty, Some(ValueType::Integer | ValueType::Boolean));
        let catalog_forbids =
            || member.is_some_and(|(class, name)| forbids_terms(catalog_type(node, class, name)));
        let terms = [
            ("unit", node.unit.as_deref()),
            ("quantity", node.quantity.as_deref()),
            ("displayUnit", node.display_unit.as_deref()),
        ];
        if let Some(pending) = self.pending.get_mut(subject) {
            if *pending && catalog_forbids() {
                *pending = false;
                for (which, term) in terms {
                    if term.is_some() {
                        diags.push(forbidden_term(subject, which));
                    }
                }
            }
            return;
        }
        self.pending.insert(subject.to_owned(), false);
        for (which, bound) in [("min", node.min.as_deref()), ("max", node.max.as_deref())] {
            let found = match bound {
                Some(CxfValue::List(_)) => "a list",
                Some(CxfValue::Bool(_)) => "a boolean",
                Some(CxfValue::Expr(text)) if blank(text) => BLANK_STRING,
                Some(CxfValue::Typed(typed)) if blank(&typed.value) => BLANK_VALUE,
                Some(
                    CxfValue::Int(_) | CxfValue::Float(_) | CxfValue::Typed(_) | CxfValue::Expr(_),
                )
                | None => continue,
            };
            diags.push(malformed(
                subject,
                format!(
                    "S231:{which} on a parameter is {found}; a bound is one number, typed literal \
                     or expression string"
                ),
            ));
        }
        if node.unit.is_none() && node.quantity.is_none() && node.display_unit.is_none() {
            return;
        }
        // A bare integer can be a Real binding. Only declarations and catalog
        // metadata determine the parameter type, never the JSON literal.
        let forbidden =
            forbids_terms(super::value_types::declared_parameter_type(node)) || catalog_forbids();
        let mut pending = !forbidden;
        for (which, term) in terms {
            let Some(term) = term else {
                continue;
            };
            if let Some(found) = term_shape::problem(term) {
                pending = false;
                diags.push(malformed(
                    subject,
                    format!("S231:{which} on a parameter is {found} — malformed term"),
                ));
                continue;
            }
            if forbidden {
                diags.push(forbidden_term(subject, which));
                continue;
            }
            // `quantity` retains its expanded IRI or literal text; only units use the table.
            if which == "quantity" {
                continue;
            }
            if let Some(found) = term_shape::unmapped_unit(term) {
                pending = false;
                diags.push(
                    Diagnostic::error(
                        DiagCode::NonSubsetConstruct,
                        format!("S231:{which} on a parameter is {found}"),
                    )
                    .with_subject(subject.to_owned()),
                );
            }
        }
        if pending && let Some(flag) = self.pending.get_mut(subject) {
            *flag = true;
        }
    }
}

fn forbidden_term(subject: &str, which: &str) -> Diagnostic {
    malformed(
        subject,
        format!("S231:{which} is not permitted on an Integer or Boolean parameter"),
    )
}

fn malformed(subject: &str, message: String) -> Diagnostic {
    Diagnostic::error(DiagCode::MalformedDocument, message).with_subject(subject.to_owned())
}
