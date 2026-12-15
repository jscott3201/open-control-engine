//! A typing token read against the document `@context` (doc 04 R-3): every `@type` value and
//! every `isOfDataType` reference, expanded in place and judged, with at most one refusal a token.
//!
//! [`read_typing`] asks these in order, and the first that refuses ends the token's checks:
//!
//! 1. **A CXF invisible character** inside its surrounding whitespace, in any
//!    namespace: `malformed-document` (GitHub #641,
//!    [`super::vocabulary_namespace::check_typing_controls`]). No reader can see it, and it escapes
//!    every other check.
//! 2. **An S231 term or an S231 look-alike once its surrounding whitespace is trimmed**:
//!    `malformed-document` (GitHub #587, issue #636,
//!    [`super::vocabulary_namespace::check_typing_whitespace`]). It would stay verbatim and be read
//!    as no S231 type, which a composite, never reading its `@type`, does not notice.
//! 3. **The expansion** ([`super::token_expansion::expand_token`]): a whole-token term match or a
//!    compact IRI through a prefix the `@context` binds is joined through the document's
//!    expansion budget, and one that does not fit is `resource-limit-exceeded` there; an absolute
//!    IRI is kept as written.
//! 4. **A namespace mismatch**: the namespace written through release 0.4.0, an `https:`
//!    spelling, any other near miss of the S231 namespace, or the prefix `S231` in another letter
//!    case: `vocabulary-namespace-mismatch` ([`super::vocabulary_namespace::check_typing`]).
//! 5. **An unknown S231 term or one in the wrong typing slot**: `malformed-document`, or
//!    `class-not-found` for an unregistered CDL block class in `@type` (GitHub #620, #638,
//!    [`super::vocabulary_terms::check_term`]). Primitives belong only in `isOfDataType`;
//!    enumeration paths may also type their members. Listing roles are checked later,
//!    once the graph has been expanded and indexed.
//! 6. **An expansion that is no absolute IRI**: `relative-iri` (issue #636, owner rulings of
//!    2026-11-28 and 2026-12-01).
//! 7. **A foreign primitive spelling in `isOfDataType`**: `unresolved-reference` (#863).
//!
//! **What an absolute IRI is here** is the predicate every identity slot and every `@context`
//! binding is held to ([`super::token_expansion::is_absolute_iri`]): an RFC 3986 scheme (a
//! letter, then letters, digits, `+`, `-` or `.`), a `:`, and a nonempty remainder with no
//! whitespace. A token is one, or expands to one, or is relative: a bare class path
//! (`CDL.Reals.Add`), a word (`NotAnIri`), a prefix that is no scheme and that nothing binds
//! (`2024:Block`, `:Block`), a first `:` followed by `//` under a prefix that is no scheme, which is
//! never expanded, bound or not (`2024://Block`, JSON-LD 1.1 §4.1.5), an empty remainder (`ab:`),
//! or whitespace anywhere in it (`ex:c d`, `S231 :Real`, `" http://example.org#Block"`). The document declares no `@base` to
//! resolve such a token against (a `@base` is refused before any slot is read), so it names no
//! class, data type or term, and the engine refuses it, as it refuses every other relative IRI.
//! Until issue #636 such a token was kept as written: a leaf's class was then looked up by the
//! text after its last `#` (a bare class path loaded as if it were the class IRI), and a
//! composite, never reading its `@type`, ran its children whatever the type said.
//!
//! The refusals of steps 4 and 5 are more specific than step 6 and win over it for one token: a
//! relative token in the S231 namespace's look-alikes (`s231:Ext Block`, prefix bound or not) or
//! under a literal `S231:` (`S231:Ext Block`) keeps the refusal it had.
//!
//! **Surrounding whitespace.** Step 2 reads the token trimmed. A token with surrounding whitespace
//! that step 2 does not refuse is not read as written by steps 4 and 5 either: unless a
//! `@context` term of exactly that spelling expands it, it is relative, and is refused at step 6
//! at once. Read as written, the prefix-case check of step 4 would have judged `"s231:Block "`
//! (trailing space, `s231` bound to another namespace) as the S231 prefix in another case, while
//! `" s231:Block"` (leading space) passed: the trailing space keeps the token from expanding
//! through its binding, the leading one hides the prefix (the review of GitHub #839).
//!
//! **A typed literal's datatype** ([`read_literal_datatypes`], issue #612) is judged here too,
//! though it is no typing token and is never expanded: one that is no absolute IRI as written is
//! `relative-iri`. A value's datatype was read by its last `#` or `/` segment, so `"double"`
//! grounded as an XML Schema double; an absolute datatype is now read only as an exact XML Schema
//! IRI. The field determines which tags are valid, even when no evaluation follows (#863).
//!
//! Each refusal bounds the token as an identifier before escaping ([`oce_diag::identifier_excerpt`]), and
//! is raised through the document's bounded diagnostic list, built only while the list has room
//! for it (GitHub issue #695): a node may carry any number of typing tokens. The subject is the
//! displayed excerpt of the node's expanded `@id`, or the quoted token where the node has none.

use crate::authored_diagnostics::AuthoredDiagnostics;
use oce_diag::{DiagCode, Diagnostic};

use super::expansion_budget::{ExpansionBudget, Site};
use super::token_expansion::{Expansion, PrefixTable, expand_token, is_absolute_iri};
use super::{vocabulary_namespace, vocabulary_terms};
use crate::dto::{CxfValue, Node, TermAttr};
use crate::ground::{GroundErr, LiteralKind, literal_kind};

/// Expand the typing token `value` in place and judge it, raising at most one refusal into
/// `diags`, in the order the module documentation gives. `slot` names it (`@type`,
/// `S231:isOfDataType`) and `owner` is the displayed node ID. Nothing is read once `budget`
/// has ended, and an expansion that does not fit `budget` leaves the token as written and ends
/// the budget there.
///
/// Cost: the checks of steps 1, 2, 4 and 5, each documented where it is defined; the expansion,
/// read in place and joined only where it is kept; and for step 6 nothing more than the
/// classification step 3 made. A refusal is built only while the list has room for it.
pub(super) fn read_typing(
    value: &mut String,
    slot: &str,
    owner: &str,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) {
    if budget.has_ended() {
        return;
    }
    if vocabulary_namespace::check_typing_controls(value, slot, owner, diags) {
        return;
    }
    // A look-alike once trimmed is joined through the budget there, and refused there when it
    // does not fit.
    if vocabulary_namespace::check_typing_whitespace(value, slot, owner, table, budget, diags) {
        return;
    }
    let relative = match expand_token(value, table) {
        Expansion::Expanded(iri) => {
            let site = Site {
                slot,
                reference: false,
                node: Some(owner),
            };
            match budget.expand(iri, value, site, diags) {
                Some(iri) => {
                    *value = iri;
                    false
                }
                // Refused there; nothing of the token is read after it.
                None => return,
            }
        }
        Expansion::Verbatim => false,
        Expansion::Relative => true,
    };
    // A padded token the whitespace rule did not refuse is not judged as written: see the module
    // documentation.
    if relative && value.trim().len() != value.len() {
        diags.raise(|| relative_typing(value, slot, owner));
        return;
    }
    // A token in the retired namespace, a near miss of the published one or under its prefix in
    // another case is not in the published one, so at most one of these two refuses it.
    if vocabulary_namespace::check_typing(value, slot, owner, diags)
        || vocabulary_terms::check_term(value, slot, owner, diags)
    {
        return;
    }
    if relative {
        diags.raise(|| relative_typing(value, slot, owner));
    } else if slot == "S231:isOfDataType"
        && matches!(
            value.rsplit([':', '#', '/']).next(),
            Some("Real" | "Boolean" | "Integer" | "String")
        )
        && super::s231_term(value).is_none()
    {
        // Check even an unused parameter: its reader otherwise falls back to the written value.
        // expand_node records the full source for the displayed owner or fallback token.
        diags.raise(|| {
            let token = oce_diag::quoted_identifier(value);
            let location = location(owner);
            Diagnostic::error(
                DiagCode::UnresolvedReference,
                format!(
                    "S231:isOfDataType `{token}` {location} is unresolved; write primitive \
                    types in the S231 namespace"
                ),
            )
            .with_subject(if owner.is_empty() {
                token
            } else {
                owner.to_owned()
            })
        });
    }
}

/// The `relative-iri` refusal of the typing token `token` in `slot` on the node `owner`, whose
/// expansion is no absolute IRI. A token that holds whitespace is quoted with its whitespace
/// shown, and the message says that no IRI holds any.
fn relative_typing(token: &str, slot: &str, owner: &str) -> Diagnostic {
    use std::fmt::Write as _;
    let visible_token = oce_diag::quoted_identifier(token);
    let subject: &str = if owner.is_empty() {
        &visible_token
    } else {
        owner
    };
    let (shown, why) = if token.trim().len() != token.len() {
        (
            format!("{:?}", oce_diag::identifier_excerpt(token)),
            "carries surrounding whitespace, which no IRI holds, so it is",
        )
    } else if token.contains(char::is_whitespace) {
        (
            format!("{:?}", oce_diag::identifier_excerpt(token)),
            "holds whitespace, which no IRI holds, so it is",
        )
    } else {
        (format!("`{visible_token}`"), "is")
    };
    let location = location(owner);
    // Leave room for the fixed explanation as well as both excerpts, so appending the
    // explanation does not reallocate the entire owner for every token in a list.
    let mut message =
        String::with_capacity(slot.len() + shown.len() + owner.len() + why.len() + 224);
    write!(
        message,
        "{slot} {shown} {location} {why} a relative IRI reference, and the document \
             declares no @base to resolve it against; write the type as an absolute IRI, or as a \
             compact IRI under a prefix the @context binds"
    )
    .expect("writing to a String");
    Diagnostic::error(DiagCode::RelativeIri, message).with_subject(subject.to_owned())
}

/// Refuse each typed literal of `node` whose datatype is no absolute IRI, as `relative-iri`
/// (issue #612): a `{"@value": …, "@type": …}` object under `S231:value`, `S231:min`,
/// `S231:max` or `S231:nominal` (an array value's elements among them), or under `S231:unit`,
/// `S231:quantity` or `S231:displayUnit`. A value's datatype was read by its last `#` or `/`
/// segment, so `"double"` grounded as `xsd:double` with no IRI at all. Unlike a typing token it
/// is never expanded against the `@context`. Wrong absolute tags are `grounding-failed`.
/// `owner` is the display excerpt of the node's expanded `@id`.
///
/// Cost: one absolute-form check, linear in the datatype, for each typed literal; nothing is
/// allocated but a refusal, built only while the list has room for it. An array value is read
/// element by element, no deeper than the JSON reader admits.
pub(super) fn read_literal_datatypes(node: &Node, owner: &str, diags: &mut AuthoredDiagnostics) {
    for (slot, value) in [
        ("S231:value", &node.value),
        ("S231:min", &node.min),
        ("S231:max", &node.max),
        ("S231:nominal", &node.nominal),
    ] {
        if let Some(value) = value {
            value_datatypes(value, slot, owner, diags);
        }
    }
    for (slot, term) in [
        ("S231:unit", &node.unit),
        ("S231:quantity", &node.quantity),
        ("S231:displayUnit", &node.display_unit),
    ] {
        if let Some(term) = term.as_deref()
            && let TermAttr::Typed { datatype, .. } = term
        {
            check_datatype(datatype, slot, owner, diags);
        }
    }
}

/// [`read_literal_datatypes`] of one value, an array value's elements included.
fn value_datatypes(value: &CxfValue, slot: &str, owner: &str, diags: &mut AuthoredDiagnostics) {
    match value {
        CxfValue::Typed(typed) => {
            check_datatype(&typed.datatype, slot, owner, diags);
        }
        CxfValue::List(values) => {
            for value in values {
                value_datatypes(value, slot, owner, diags);
            }
        }
        _ => {}
    }
}

/// Render the bounded owner directly into the diagnostic, without a temporary copy per token.
pub(super) fn location(owner: &str) -> impl std::fmt::Display + '_ {
    struct Location<'a>(&'a str);
    impl std::fmt::Display for Location<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            if self.0.is_empty() {
                f.write_str("on a node without @id")
            } else {
                write!(f, "on node `{}`", self.0)
            }
        }
    }
    Location(owner)
}

fn check_datatype(datatype: &str, slot: &str, owner: &str, diags: &mut AuthoredDiagnostics) {
    let absolute = is_absolute_iri(datatype);
    let kind = literal_kind(datatype);
    let expected = match slot {
        "S231:value" => {
            if matches!(
                kind,
                Some(LiteralKind::Real | LiteralKind::Integer | LiteralKind::Boolean)
            ) {
                return;
            }
            None
        }
        "S231:min" | "S231:max" | "S231:nominal" => {
            if matches!(kind, Some(LiteralKind::Real | LiteralKind::Integer)) {
                return;
            }
            Some("a supported numeric XML Schema datatype")
        }
        _ => {
            if matches!(kind, Some(LiteralKind::Text)) {
                return;
            }
            Some("`http://www.w3.org/2001/XMLSchema#string`")
        }
    };
    let build = || {
        if !absolute {
            return relative_datatype(datatype, slot, owner);
        }
        let shown = oce_diag::quoted_identifier(datatype);
        let message = match expected {
            None => GroundErr::UnknownDatatype(shown.clone()).to_string(),
            Some(want) => format!(
                "{slot} typed literal {} has datatype `{shown}`; expected {want}",
                location(owner)
            ),
        };
        Diagnostic::error(DiagCode::GroundingFailed, message).with_subject(if owner.is_empty() {
            shown
        } else {
            owner.to_owned()
        })
    };
    if owner.is_empty() {
        diags.raise_on(datatype, build);
    } else {
        // expand_node registers the full node identity once for all its findings.
        diags.raise(build);
    }
}

/// The `relative-iri` refusal of a typed literal in `slot` on the node `owner` whose datatype,
/// `datatype`, is no absolute IRI. The datatype is quoted as an excerpt, its whitespace shown. The
/// subject is `owner`, or, on a node with no `@id`, the datatype's visible excerpt, bare, as
/// [`relative_typing`]'s is.
fn relative_datatype(datatype: &str, slot: &str, owner: &str) -> Diagnostic {
    let visible_datatype = oce_diag::quoted_identifier(datatype);
    let shown = if datatype.contains(char::is_whitespace) || datatype.is_empty() {
        format!("{:?}", oce_diag::identifier_excerpt(datatype))
    } else {
        format!("`{visible_datatype}`")
    };
    let subject: &str = if owner.is_empty() {
        &visible_datatype
    } else {
        owner
    };
    let location = location(owner);
    Diagnostic::error(
        DiagCode::RelativeIri,
        format!(
            "{slot} typed literal {location} has the datatype {shown}, a relative IRI \
             reference, and the document declares no @base to resolve it against; write the \
             datatype as an absolute IRI, such as `http://www.w3.org/2001/XMLSchema#double`"
        ),
    )
    .with_subject(subject.to_owned())
}

#[cfg(test)]
#[path = "typing_tokens_tests.rs"]
mod tests;
