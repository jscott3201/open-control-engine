//! The one namespace the importer reads the S231 vocabulary in, and the refusal of every other
//! (GitHub #527).
//!
//! The exporter binds the `S231` prefix to [`S231_CONTEXT_IRI`], the namespace the
//! OpenBuildingControl (OBC) specification lists (OBC §11.3) and modelica-json's `CXF-Core.jsonld`
//! binds. The importer reads the vocabulary in that namespace and in no other:
//!
//! - **`S231` bound to any other IRI is refused**, the `https:` spelling of the same host and
//!   path included: an IRI is compared as a string, and a document under another binding does not
//!   use this vocabulary.
//! - **Any prefix bound to [`RETIRED_NAMESPACE`] is refused.** That is the IRI this engine wrote
//!   through release 0.4.0. A document of that layout is refused, never read: there is no second
//!   spelling, alias or importer for it.
//! - **A document that binds no `S231` prefix** has compact `S231:` keys with no IRI at all; they
//!   are read in [`S231_CONTEXT_IRI`], as before.
//! - **Another prefix bound to [`S231_CONTEXT_IRI`]** (`"s231"`, say) is the same namespace under
//!   another name and stays accepted; [`super::property_keys`] normalizes keys written through it.
//! - **A typing token in [`RETIRED_NAMESPACE`]** (a `@type` value or an `isOfDataType` reference
//!   written as a full IRI) is refused. Types are otherwise read by their trailing term in any
//!   namespace, which is unchanged.
//! - **A typing token in the `https:` spelling of either namespace** is refused, whatever its term
//!   (GitHub #620; the class `ExtensionBlock` since GitHub #582). The vocabulary is read only in
//!   [`S231_CONTEXT_IRI`], the way a modeled key is read, so such a token would be read by its
//!   trailing term, and `ExtensionBlock` as an ordinary class, lowering an extension block that
//!   lists children as a composite. A modeled key in the same namespaces is refused for the same
//!   reason ([`super::property_keys`]). A token in [`S231_CONTEXT_IRI`] must then name a term of the
//!   vocabulary ([`super::vocabulary_terms`]).
//! - **A typing token that only resembles the S231 vocabulary** is refused the same way, whatever
//!   its term (issue #636; owner ruling of 2026-11-28). Two spellings, read after expansion:
//!   - one in a near miss of [`S231_CONTEXT_IRI`] that [`namespace_near_miss`] reads: the scheme,
//!     the host or the path in another ASCII letter case, a default or empty port, `https:`, a
//!     missing, repeated or wrong separator, or an empty path segment, alone or together
//!     (`HTTP://data.ashrae.org/S231#ExtensionBlock`, `http://data.ashrae.org/s231#RealOutput`,
//!     `http://data.ashrae.org:80/S231/Block`, `http://data.ashrae.org//S231#Block`; the last
//!     since the owner ruling of 2026-12-01, issue #830);
//!   - one that, as read, begins with `S231:` in another letter case (`s231:ExtensionBlock`, a
//!     long s for the `S`), compared over Unicode's full case mappings as a key's prefix is
//!     ([`super::unread_modeled_key`]). A prefix the `@context` binds is read through its binding:
//!     to [`S231_CONTEXT_IRI`] it is that namespace, and to any other it is that namespace's. So
//!     this is a token no binding expanded (the prefix unbound, or bound and the token not
//!     expanded: whitespace after the `:`, or `//`), or one another term expands to such a
//!     spelling.
//!
//!   Every case variant of an S231 term is refused, under two codes: these look-alikes as
//!   `vocabulary-namespace-mismatch`, and a term in another case in the namespace itself
//!   (`S231:extensionblock`) as `malformed-document` by the vocabulary rule
//!   ([`super::vocabulary_terms`], GitHub #620).
//!
//!   The near-miss classes are the closed list the owner ruled on 2026-11-20 (issue #675) and
//!   extended since (issues #691, #830, #636): past them a namespace is read as written, with no
//!   RFC 3986 normalisation, and a token in it is read as before, by its trailing term and on a
//!   composite not at all. So these still load, written as absolute IRIs: a percent-encoded octet
//!   (`…/%53231#`), a letter that is a case of an ASCII one only under Unicode's mappings
//!   (`…/ſ231#`), dot segments (`…/./S231#`, `…/x/../S231#`), a query or a path parameter
//!   (`…/S231?#`, `…/S231;x#`), another host (`www.`, a trailing dot, a host only an IDNA
//!   mapping would equate: `data.aſhrae.org`, a fullwidth `ｄ`), another port (`:8080`, `:080`),
//!   user information, a near miss of the retired namespace other than its exact `https:`
//!   spelling (`HTTP://data.ashrae.org/S231P#`, `…/s231p#`), and a token whose prefix is no case
//!   of `S231` but is an RFC 3986 scheme (`S2310:Block`). One whose prefix is no scheme (a
//!   fullwidth or Cyrillic letter, a combining mark) and that no binding expands is relative, and
//!   is refused as such ([`super::typing_tokens`], issue #636).
//! - **A typing token that carries a CXF invisible character**
//!   ([`crate::format_controls`]) inside its surrounding whitespace, in any
//!   namespace, is refused as `malformed-document` (GitHub #641), before any other check on it:
//!   such a token escapes every other check, and no reader can see the character.
//! - **A typing token that names an S231 term only once its surrounding whitespace is trimmed**
//!   (`"S231:ExtensionBlock "`, `" S231:Real"`) is refused as `malformed-document` (GitHub #587),
//!   as a whitespace near-miss property key is ([`super::property_keys`]). No whitespace-bearing
//!   token expands, so it would be kept as written and read as no S231 type at all: a composite
//!   never reads its `@type`, so a root typed `"S231:ExtensionBlock "` with a child loaded and ran
//!   the child. The check reads the trimmed token the way the resolver reads an S231 type (a
//!   literal `S231:` prefix, else the expanded IRI) in [`S231_CONTEXT_IRI`] and in
//!   [`FOREIGN_NAMESPACES`], and replaces the checks above for that token. A trimmed token that is
//!   one of the look-alikes above is refused the same way (issue #636): `" s231:ExtensionBlock"`,
//!   `" HTTP://data.ashrae.org/S231#Block "`, one refusal, the spelling it offers built from the
//!   trimmed token.
//!
//! The check reads the effective prefix table, and runs only on a context no other rule refused: a
//! term bound to two different IRIs across the maps of a `@context` list is refused before it, as
//! `NonSubsetConstruct` (issue #902), so each term the check judges has one IRI.
//!
//! Every refusal here and the per-key refusal in [`super::property_keys`] carries
//! [`DiagCode::VocabularyNamespaceMismatch`] and a message naming the IRI found and the IRI
//! expected.

use oce_diag::{DiagCode, Diagnostic};

use super::expansion_budget::{ExpansionBudget, Site};
use super::token_expansion::{Expansion, Iri, PrefixTable, expand_token};
use super::unread_modeled_key::{differs_in_case_only, under_s231_host};
use crate::authored_diagnostics::AuthoredDiagnostics;
use crate::export::S231_CONTEXT_IRI;
use crate::format_controls::{describe, first_invisible};
use crate::namespace_near_miss::namespace_near_miss;
use crate::resolve::extension_blocks::EXTENSION_BLOCK_TERM;

use oce_diag::visible;

/// The namespace IRI this engine bound through release 0.4.0. Kept only to refuse it.
pub(super) const RETIRED_NAMESPACE: &str = "http://data.ashrae.org/S231P#";

/// The `https:` spelling of [`S231_CONTEXT_IRI`]: a different IRI, one character from the right
/// one.
const HTTPS_NEAR_MISS: &str = "https://data.ashrae.org/S231#";

/// The `https:` spelling of [`RETIRED_NAMESPACE`]. Nothing wrote it; it is listed so that a
/// modeled key spelled in it keeps the refusal it has had since issue #383.
const HTTPS_RETIRED_NEAR_MISS: &str = "https://data.ashrae.org/S231P#";

/// Namespaces a modeled term may be keyed in by mistake. A modeled term spelled in one of them is
/// refused, never passed through: passing it through would drop the property silently.
pub(super) const FOREIGN_NAMESPACES: [&str; 3] =
    [RETIRED_NAMESPACE, HTTPS_NEAR_MISS, HTTPS_RETIRED_NEAR_MISS];

/// Refuse every `@context` binding that spells the S231 vocabulary in another namespace, in term
/// order (the table is sorted, so the refusal list is deterministic).
pub(super) fn check_bindings(table: &PrefixTable, diags: &mut AuthoredDiagnostics) {
    for (term, iri) in table {
        let refused = if term == "S231" {
            iri != S231_CONTEXT_IRI
        } else {
            iri == RETIRED_NAMESPACE
        };
        if refused {
            diags.raise_on(term, || {
                let (term, iri) = (
                    oce_diag::quoted_identifier(term),
                    oce_diag::quoted_identifier(iri),
                );
                Diagnostic::error(
                    DiagCode::VocabularyNamespaceMismatch,
                    format!(
                        "@context term `{term}` binds `{iri}`; the S231 vocabulary is read only \
                         in `{S231_CONTEXT_IRI}`"
                    ),
                )
                .with_subject(term)
            });
        }
    }
}

/// Refuse a typing token (`@type` value or `isOfDataType` reference, after expansion) in
/// [`RETIRED_NAMESPACE`], [`HTTPS_RETIRED_NEAR_MISS`], a near miss of [`S231_CONTEXT_IRI`] with its
/// path in any ASCII letter case ([`HTTPS_NEAR_MISS`] among them), or written with the prefix
/// `S231` in another letter case ([`s231_prefix_in_another_case`]); returns whether it refused. A
/// type is recognised by its trailing term in any namespace, so without this a full IRI in one of
/// them would be read through it as if it were the S231 vocabulary's, and on a composite not at
/// all (GitHub #527, #582; every `https:` term since GitHub #620; every near miss and case variant
/// since issue #636). The class `ExtensionBlock` keeps its own message. `owner` is the displayed
/// excerpt of the expanded node ID.
///
/// Work is a prefix comparison with each constant namespace, one near-miss check, linear in the
/// token, and a look for a `:` in the token's first bytes, no further than a case variant of
/// `S231:` reaches; none of it allocates. The refusal, built only while the list has room for
/// it, quotes the token, the namespace as written and the term as excerpts with format and
/// control characters escaped.
pub(super) fn check_typing(
    token: &str,
    slot: &str,
    owner: &str,
    diags: &mut AuthoredDiagnostics,
) -> bool {
    // The namespace the token is in, as written, and for all but the retired one the term it
    // names there.
    let found = if token.starts_with(RETIRED_NAMESPACE) {
        Some((RETIRED_NAMESPACE, None))
    } else if let Some(term) = token.strip_prefix(HTTPS_RETIRED_NEAR_MISS) {
        Some((HTTPS_RETIRED_NEAR_MISS, Some(term)))
    } else if let Some(miss) = namespace_near_miss(token, S231_CONTEXT_IRI) {
        Some((miss.written, Some(miss.local)))
    } else if let Some((prefix, term)) = s231_prefix_in_another_case(token) {
        diags.raise(|| prefix_case_refusal(token, prefix, term, slot, owner));
        return true;
    } else {
        None
    };
    let Some((namespace, term)) = found else {
        return false;
    };
    // One node may carry any number of typing tokens, each refused about the same `@id`, so the
    // refusal is built only while the list has room for it (GitHub issue #695).
    diags.raise(|| {
        let quoted = oce_diag::quoted_identifier(token);
        let subject: &str = if owner.is_empty() { &quoted } else { owner };
        let location = super::typing_tokens::location(owner);
        let namespace = oce_diag::quoted_identifier(namespace);
        let message = match term {
            None => format!(
                "{slot} `{quoted}` {location} is in `{namespace}`; the S231 vocabulary is \
                 read only in `{S231_CONTEXT_IRI}`"
            ),
            // The namespace alone names nothing, so no spelling of a term is offered.
            Some("") => format!(
                "{slot} `{quoted}` {location} is `{namespace}` with no term after it; the \
                 S231 vocabulary is read only in `{S231_CONTEXT_IRI}`; write the type as `S231:` \
                 followed by the term it means"
            ),
            Some(term) if slot == "@type" && term == EXTENSION_BLOCK_TERM => format!(
                "{slot} `{quoted}` {location} names the class `{EXTENSION_BLOCK_TERM}` in \
                 `{namespace}`; the S231 vocabulary is read only in `{S231_CONTEXT_IRI}`; write \
                 it as `S231:{EXTENSION_BLOCK_TERM}`"
            ),
            // No spelling is offered for a term that holds whitespace: none with it names a term
            // (GitHub #602).
            Some(term) if term.contains(char::is_whitespace) => format!(
                "{slot} `{quoted}` {location} is in `{namespace}`; the S231 vocabulary is \
                 read only in `{S231_CONTEXT_IRI}`; write the S231 term with no whitespace"
            ),
            Some(term) => {
                let named = oce_diag::quoted_identifier(term);
                format!(
                    "{slot} `{quoted}` {location} is in `{namespace}`; the S231 vocabulary \
                     is read only in `{S231_CONTEXT_IRI}`; write it as `S231:{named}`"
                )
            }
        };
        Diagnostic::error(DiagCode::VocabularyNamespaceMismatch, message).with_subject(subject)
    });
    true
}

/// The most bytes a case variant of `S231:` can take: three for each character of `S231` (the
/// widest case variant of an ASCII letter, U+212A, is three bytes), and the `:`.
const S231_PREFIX_CASE_LEAD: usize = 3 * "S231".len() + 1;

/// The prefix and the term of the expanded typing token `token` when it is written with the
/// prefix `S231` in another letter case (`s231:ExtensionBlock`, `\u{17F}231:Real`), compared over
/// Unicode's full case mappings, or `None`. The `:` is looked for in the first
/// [`S231_PREFIX_CASE_LEAD`] bytes only, so a token of any length costs the same.
fn s231_prefix_in_another_case(token: &str) -> Option<(&str, &str)> {
    let colon = token
        .bytes()
        .take(S231_PREFIX_CASE_LEAD)
        .position(|b| b == b':')?;
    let (prefix, term) = (&token[..colon], &token[colon + 1..]);
    differs_in_case_only(prefix.chars(), "S231").then_some((prefix, term))
}

/// Whether the expansion `iri` may be a look-alike of the S231 vocabulary, judged on its first
/// bytes without reading it whole: under the S231 host ([`under_s231_host`]), or beginning with
/// `S231:` in another letter case. Only such an expansion is joined to be judged.
fn may_resemble_s231(iri: Iri<'_>) -> bool {
    if under_s231_host(iri) {
        return true;
    }
    let (lead, held) = iri.lead::<S231_PREFIX_CASE_LEAD>();
    let Some(colon) = lead[..held].iter().position(|b| *b == b':') else {
        return false;
    };
    // A `:` is one ASCII byte, never inside a character, so what precedes it is whole.
    std::str::from_utf8(&lead[..colon])
        .is_ok_and(|prefix| differs_in_case_only(prefix.chars(), "S231"))
}

/// The refusal of the typing token `token` in `slot` on the node `owner`, which begins with
/// `prefix` and a `:`, `S231:` in another letter case, before `term`. The token is quoted as it
/// is read: kept as written where no binding expanded it, whether the `@context` binds the prefix
/// or not, or as another term expanded it; the message says only what holds in each case. A
/// term that holds whitespace is offered no spelling (GitHub #602), and neither is an empty one.
fn prefix_case_refusal(
    token: &str,
    prefix: &str,
    term: &str,
    slot: &str,
    owner: &str,
) -> Diagnostic {
    let quoted = oce_diag::quoted_identifier(token);
    let subject: &str = if owner.is_empty() { &quoted } else { owner };
    let location = super::typing_tokens::location(owner);
    let named = oce_diag::quoted_identifier(term);
    let prefix = visible(prefix);
    let message = if term.is_empty() {
        format!(
            "{slot} `{quoted}` {location} is `{prefix}:`, which is `S231:` in another \
             letter case, with no term after it; the S231 vocabulary is read only in \
             `{S231_CONTEXT_IRI}`; write the type as `S231:` followed by the term it means"
        )
    } else if term.contains(char::is_whitespace) {
        format!(
            "{slot} `{quoted}` {location} begins `{prefix}:`, which is `S231:` in another \
             letter case, and is read as no S231 term; the S231 vocabulary is read only in \
             `{S231_CONTEXT_IRI}`; write the S231 term with no whitespace"
        )
    } else {
        format!(
            "{slot} `{quoted}` {location} begins `{prefix}:`, which is `S231:` in another \
             letter case, and is read as no S231 term; the S231 vocabulary is read only in \
             `{S231_CONTEXT_IRI}`; write it as `S231:{named}`"
        )
    };
    Diagnostic::error(DiagCode::VocabularyNamespaceMismatch, message)
        .with_subject(subject.to_owned())
}

/// How a typing token resembles the S231 vocabulary once its surrounding whitespace is trimmed:
/// the namespace as it writes it, or the prefix in another letter case.
enum LookAlike<'a> {
    /// A near miss of [`S231_CONTEXT_IRI`], as written.
    Namespace(&'a str),
    /// `S231` in another letter case.
    Prefix(&'a str),
}

/// The refusal of the typing token `token` in `slot` on the node `owner`, which is the look-alike
/// `found` naming `term` only once its surrounding whitespace is trimmed: `malformed-document`, as
/// every whitespace near miss of a typing token is, with the spelling to write built from the
/// trimmed token, and none where the term is empty or holds whitespace too.
fn whitespace_look_alike_refusal(
    token: &str,
    found: &LookAlike<'_>,
    term: &str,
    slot: &str,
    owner: &str,
) -> Diagnostic {
    let visible_token = oce_diag::quoted_identifier(token);
    let subject: &str = if owner.is_empty() {
        &visible_token
    } else {
        owner
    };
    let named = oce_diag::quoted_identifier(term);
    let place = match found {
        LookAlike::Namespace(written) => format!("in `{}`", oce_diag::quoted_identifier(written)),
        LookAlike::Prefix(prefix) => format!(
            "after `{}:`, which is `S231:` in another letter case",
            visible(prefix)
        ),
    };
    let debug_token = oce_diag::identifier_excerpt(token);
    let location = super::typing_tokens::location(owner);
    let message = if term.is_empty() {
        format!(
            "{slot} {debug_token:?} {location} carries surrounding whitespace; without it, it \
             names no term {place}; write the type as `S231:` followed by the term it means"
        )
    } else if term.contains(char::is_whitespace) {
        format!(
            "{slot} {debug_token:?} {location} carries surrounding whitespace, and whitespace \
             inside it too, so as written it names no term {place}; write the S231 term with no \
             whitespace"
        )
    } else {
        format!(
            "{slot} {debug_token:?} {location} carries surrounding whitespace; without it, it \
             names `{named}` {place}; write it as `S231:{named}`"
        )
    };
    Diagnostic::error(DiagCode::MalformedDocument, message).with_subject(subject.to_owned())
}

/// Refuse a typing token (`@type` value or `isOfDataType` reference, as written, in any
/// namespace) that carries a CXF invisible character ([`crate::format_controls`])
/// inside its surrounding whitespace (GitHub #641; owner ruling of 2026-11-12); returns whether it
/// refused, in which case the caller skips every later check for the token. No reader can see
/// such a character, and a token carrying one escapes every other check: before or inside the
/// `S231:` prefix it never expands, so it is read as no S231 type, and a nested composite typed
/// `"\u{200B}S231:ExtensionBlock"` lowered its children as a composite. The check runs first: a
/// token with surrounding whitespace and such a character inside is this refusal, and surrounding
/// whitespace alone, a tab or a line break included, is left to [`check_typing_whitespace`]. The
/// message names the first such code point and quotes the token as an excerpt with each such
/// character escaped ([`oce_diag::visible`]).
pub(super) fn check_typing_controls(
    token: &str,
    slot: &str,
    owner: &str,
    diags: &mut AuthoredDiagnostics,
) -> bool {
    let Some(invisible) = first_invisible(token.trim()) else {
        return false;
    };
    diags.raise(|| {
        let quoted = oce_diag::quoted_identifier(token);
        let subject = if owner.is_empty() { &quoted } else { owner };
        let location = super::typing_tokens::location(owner);
        Diagnostic::error(
            DiagCode::MalformedDocument,
            format!(
                "{slot} `{quoted}` {location} carries {}, which no reader can see; write \
                 the type without invisible characters",
                describe(invisible)
            ),
        )
        .with_subject(subject.to_owned())
    });
    true
}

/// Refuse a typing token (`@type` value or `isOfDataType` reference, as written) that names a
/// term in the S231 vocabulary's namespace, or in one of [`FOREIGN_NAMESPACES`], only once its
/// surrounding whitespace is trimmed (GitHub #587), or that is a look-alike [`check_typing`]
/// refuses only once it is trimmed: a near miss of [`S231_CONTEXT_IRI`] or a token beginning with
/// `S231:` in another letter case (issue #636), read in the trimmed token's expansion where a
/// binding expands it and in the trimmed token otherwise. Returns whether it refused, in which
/// case the caller skips [`check_typing`] for the token. `owner` is the displayed node ID.
/// One refusal for one token, `malformed-document`, the spelling it offers built from the trimmed
/// token.
///
/// Whitespace is what [`str::trim`] removes. A token with whitespace inside only (`"S231: Real"`)
/// is not a near miss and is left to the later checks of [`super::typing_tokens`]: under a
/// literal `S231:` it names no term of the vocabulary, and otherwise it is relative. One
/// with surrounding whitespace and whitespace inside (`" S231: Real"`) is refused, but its message
/// offers no spelling, since none without the surrounding whitespace names a term (GitHub #602).
/// The message quotes the token and the term as excerpts ([`crate::excerpt`]).
///
/// Cost: the trimmed token's expansion is read in place, and joined, through `budget`, only where
/// its first bytes ([`may_resemble_s231`]) say it may be a look-alike: as a typing token with no
/// whitespace is joined. One that does not fit is refused there, and this returns `true`.
pub(super) fn check_typing_whitespace(
    token: &str,
    slot: &str,
    owner: &str,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) -> bool {
    let trimmed = token.trim();
    if trimmed == token {
        return false;
    }
    // The trimmed token's expansion is read in place here: a node may carry any number of such
    // tokens through a prefix bound to an IRI of any length (GitHub issue #709). Only a
    // look-alike is joined, through the budget ([`look_alike_once_trimmed`]).
    // What the `@context` binds holds no whitespace and neither does what is joined to it, so
    // only a term the document wrote out is read for whitespace below: reading a bound one would
    // cost the binding again for every token. (What follows a literal `S231:` is the document's
    // text whatever the token expands to, so it is never taken for bound; no table the
    // `@context` pass admits holds a term that makes the difference.)
    let (iri, bound) = match expand_token(trimmed, table) {
        Expansion::Expanded(iri) => (iri, !trimmed.starts_with("S231:")),
        Expansion::Verbatim | Expansion::Relative => (Iri::whole(trimmed), false),
    };
    let named = match trimmed.strip_prefix("S231:") {
        Some(term) => Some((S231_CONTEXT_IRI, Iri::whole(term))),
        None => std::iter::once(S231_CONTEXT_IRI)
            .chain(FOREIGN_NAMESPACES)
            .find_map(|namespace| Some((namespace, iri.strip_prefix(namespace)?))),
    };
    let Some((namespace, term)) = named.filter(|(_, term)| !term.is_empty()) else {
        let expanded = bound.then_some(iri);
        return look_alike_once_trimmed(token, trimmed, expanded, slot, owner, budget, diags);
    };
    diags.raise(|| {
        let (visible_token, named) = (oce_diag::quoted_identifier(token), term.excerpt());
        let debug_token = oce_diag::identifier_excerpt(token);
        let subject = if owner.is_empty() {
            &visible_token
        } else {
            owner
        };
        let location = super::typing_tokens::location(owner);
        let message = if !bound && term.contains_whitespace() {
            // No spelling of it without the surrounding whitespace names a term, so none is
            // offered.
            format!(
                "{slot} {debug_token:?} {location} carries surrounding whitespace, and \
                 whitespace inside it too, so it names no term in `{namespace}` as written; write \
                 the S231 term with no whitespace"
            )
        } else {
            format!(
                "{slot} {debug_token:?} {location} carries surrounding whitespace; without it, \
                 it names `{named}` in `{namespace}`; write it as `S231:{named}`"
            )
        };
        Diagnostic::error(DiagCode::MalformedDocument, message).with_subject(subject.to_owned())
    });
    true
}

/// Refuse the typing token `token`, whose surrounding whitespace leaves `trimmed`, where the
/// trimmed token is a look-alike [`check_typing`] would refuse: what a binding expands it to
/// (`expanded`), or `trimmed` itself where none does (issue #636). Returns whether it refused,
/// or the expansion did not fit `budget` and was refused there.
fn look_alike_once_trimmed(
    token: &str,
    trimmed: &str,
    expanded: Option<Iri<'_>>,
    slot: &str,
    owner: &str,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) -> bool {
    let joined;
    let read = match expanded {
        Some(iri) => {
            if !may_resemble_s231(iri) {
                return false;
            }
            let site = Site {
                slot,
                reference: false,
                node: Some(owner),
            };
            let Some(iri) = budget.expand(iri, trimmed, site, diags) else {
                return true;
            };
            joined = iri;
            joined.as_str()
        }
        None => trimmed,
    };
    let (found, term) = if let Some(miss) = namespace_near_miss(read, S231_CONTEXT_IRI) {
        (LookAlike::Namespace(miss.written), miss.local)
    } else if let Some((prefix, term)) = s231_prefix_in_another_case(read) {
        (LookAlike::Prefix(prefix), term)
    } else {
        return false;
    };
    diags.raise(|| whitespace_look_alike_refusal(token, &found, term, slot, owner));
    true
}

/// The refusal for a modeled term keyed by its full IRI in a foreign namespace.
pub(super) fn foreign_key(key: &str, subject: &str, term: &str, namespace: &str) -> Diagnostic {
    let key = crate::excerpt::quoted_key(key);
    Diagnostic::error(
        DiagCode::VocabularyNamespaceMismatch,
        [
            "property `",
            &key,
            "` on node `",
            subject,
            "` names the modeled term `",
            term,
            "` in `",
            namespace,
            "`; the S231 vocabulary is read only in `",
            S231_CONTEXT_IRI,
            "`; write it as `S231:",
            term,
            "`",
        ]
        .concat(),
    )
    .with_subject(subject)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(bindings: &[(&str, &str)]) -> PrefixTable {
        bindings
            .iter()
            .map(|(term, iri)| ((*term).to_owned(), (*iri).to_owned()))
            .collect()
    }

    fn refusals(bindings: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut diags = AuthoredDiagnostics::new();
        check_bindings(&table(bindings), &mut diags);
        diags
            .into_iter()
            .map(|diag| {
                assert_eq!(diag.code, DiagCode::VocabularyNamespaceMismatch);
                assert!(diag.is_error());
                (diag.subject.expect("subject").to_string(), diag.message)
            })
            .collect()
    }

    #[test]
    fn the_published_binding_no_binding_and_another_prefix_name_are_accepted() {
        assert!(refusals(&[("S231", S231_CONTEXT_IRI)]).is_empty());
        assert!(refusals(&[]).is_empty());
        assert!(refusals(&[("ex", "http://example.org#")]).is_empty());
        assert!(refusals(&[("s231", S231_CONTEXT_IRI)]).is_empty());
        assert!(refusals(&[("S231", S231_CONTEXT_IRI), ("cdl", S231_CONTEXT_IRI)]).is_empty());
    }

    #[test]
    fn s231_bound_to_any_other_iri_is_refused_naming_both_iris() {
        for found in [
            RETIRED_NAMESPACE,
            HTTPS_NEAR_MISS,
            "http://data.ashrae.org/S231",
            "http://data.ashrae.org/S231/",
            "http://data.ashrae.org/s231#",
            "http://data.ashrae.org/S231#x",
            "http://example.org#",
        ] {
            assert_eq!(
                refusals(&[("S231", found)]),
                [(
                    "S231".to_owned(),
                    format!(
                        "@context term `S231` binds `{found}`; the S231 vocabulary is read only \
                         in `http://data.ashrae.org/S231#`"
                    )
                )],
                "{found}"
            );
        }
    }

    #[test]
    fn a_namespace_mismatch_quotes_the_authored_binding_or_term() {
        let lead = format!("urn:{}", "x".repeat(504));
        for (field, shown) in [
            (
                format!("{lead}界{}", "z".repeat((1 << 20) - 511)),
                format!("{lead}…"),
            ),
            ("urn:x\u{202e}z".to_owned(), "urn:x\\u{202E}z".to_owned()),
        ] {
            for (term, iri, subject) in [
                ("S231", field.as_str(), "S231"),
                (field.as_str(), RETIRED_NAMESPACE, shown.as_str()),
            ] {
                let refused = refusals(&[(term, iri)]);
                assert_eq!(refused.len(), 1);
                assert_eq!(refused[0].0, subject);
                assert!(refused[0].1.len() < 768 && refused[0].1.contains(&format!("`{shown}`")));
            }
        }
    }

    #[test]
    fn the_retired_namespace_is_refused_under_any_prefix_name() {
        for term in ["S231P", "s231", "old", "base"] {
            let refused = refusals(&[("S231", S231_CONTEXT_IRI), (term, RETIRED_NAMESPACE)]);
            assert_eq!(refused.len(), 1, "{term}");
            assert_eq!(refused[0].0, term);
            assert!(refused[0].1.contains(RETIRED_NAMESPACE), "{}", refused[0].1);
            assert!(refused[0].1.contains(S231_CONTEXT_IRI), "{}", refused[0].1);
        }
    }

    #[test]
    fn every_offending_binding_is_reported_in_term_order() {
        let refused = refusals(&[
            ("zeta", RETIRED_NAMESPACE),
            ("S231", RETIRED_NAMESPACE),
            ("alpha", RETIRED_NAMESPACE),
            ("ex", "http://example.org#"),
        ]);
        let subjects: Vec<&str> = refused
            .iter()
            .map(|(subject, _)| subject.as_str())
            .collect();
        assert_eq!(subjects, ["S231", "alpha", "zeta"]);
    }

    #[test]
    fn the_s231_prefix_is_found_in_another_case_and_read_no_further_than_one_reaches() {
        for (token, prefix, term) in [
            ("s231:ExtensionBlock", "s231", "ExtensionBlock"),
            ("\u{17F}231:Real", "\u{17F}231", "Real"),
            ("s231:", "s231", ""),
            ("s231:a:b", "s231", "a:b"),
            (
                "s231://data.ashrae.org/S231#Real",
                "s231",
                "//data.ashrae.org/S231#Real",
            ),
        ] {
            assert_eq!(
                s231_prefix_in_another_case(token),
                Some((prefix, term)),
                "{token}"
            );
        }
        let long = "s".repeat(1 << 20);
        for token in [
            "S231:ExtensionBlock",
            "s232:Block",
            "Ss231:Block",
            "s2310:Block",
            "\u{FF33}231:Block",
            "s231",
            ":s231",
            "",
            "http://data.ashrae.org/S231#Block",
            &format!("{long}:Block"),
            &format!("s231{long}:Block"),
        ] {
            assert_eq!(
                s231_prefix_in_another_case(token),
                None,
                "{:?}",
                token.get(..16)
            );
        }
    }

    #[test]
    fn only_an_expansion_whose_first_bytes_may_resemble_s231_is_joined() {
        for iri in [
            "http://data.ashrae.org/S231#Block",
            "HTTPS://DATA.ASHRAE.ORG",
            "http://data.ashrae.org:80/p#Block",
            "http://data.ashrae.org#x",
            "s231:Block",
            "\u{17F}231:Real",
            "s231:",
        ] {
            assert!(may_resemble_s231(Iri::whole(iri)), "{iri}");
        }
        for iri in [
            "http://example.org/S231#Block",
            "http://www.data.ashrae.org/S231#Block",
            "http://data.ashrae.orgx/S231#Block",
            "ftp://data.ashrae.org/S231#Block",
            "S231:Block",
            "s232:Block",
            "urn:s231:Block",
            "s231",
            "",
        ] {
            assert!(!may_resemble_s231(Iri::whole(iri)), "{iri}");
        }
        // Read across the two pieces of an expansion, the bound IRI and the token's suffix.
        let bound = table(&[("p", "http://data.ash"), ("q", "s2")]);
        for (token, resembles) in [("p:rae.org/S231#X", true), ("q:31:X", true), ("p:x", false)] {
            let Expansion::Expanded(iri) = expand_token(token, &bound) else {
                panic!("{token} expands");
            };
            assert_eq!(may_resemble_s231(iri), resembles, "{token}");
        }
    }

    #[test]
    fn a_typing_token_costs_one_near_miss_check_whatever_its_length() {
        use crate::namespace_near_miss::checks_made_by;
        let long = format!("http://example.org#{}", "B".repeat(1 << 20));
        for (token, refused) in [
            ("http://example.org#Block", false),
            (long.as_str(), false),
            ("S231:Block", false),
            ("HTTP://data.ashrae.org/S231#Block", true),
            ("http://data.ashrae.org/s231#Block", true),
            ("s231:Block", true),
        ] {
            let mut diags = AuthoredDiagnostics::new();
            let (checks, found) = checks_made_by(|| check_typing(token, "@type", "n", &mut diags));
            assert_eq!((checks, found), (1, refused), "{:?}", token.get(..40));
            assert_eq!(diags.len(), usize::from(refused));
        }
        // The retired namespace and its `https:` spelling are refused before any check.
        for token in [
            "http://data.ashrae.org/S231P#Real",
            "https://data.ashrae.org/S231P#Real",
        ] {
            let mut diags = AuthoredDiagnostics::new();
            let (checks, found) = checks_made_by(|| check_typing(token, "@type", "n", &mut diags));
            assert_eq!((checks, found), (0, true), "{token}");
        }
    }

    #[test]
    fn another_prefix_bound_to_a_near_miss_is_not_a_binding_refusal() {
        // Its modeled keys are refused one by one in `property_keys`; an unrelated use of the
        // IRI is not this engine's to judge.
        assert!(refusals(&[("x", HTTPS_NEAR_MISS)]).is_empty());
        assert!(refusals(&[("x", HTTPS_RETIRED_NEAR_MISS)]).is_empty());
    }
}
