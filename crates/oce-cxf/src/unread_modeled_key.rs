//! A key one edit from a modeled property that reading does not reach, and its refusal (issue
//! #691; owner rulings of 2026-11-28).
//!
//! A key is a modeled property only when its expanded IRI is `<namespace><term>` byte for byte
//! ([`super::property_keys`]). A key one edit from that is "another vocabulary's" to the reader:
//! it stayed in the pass-through map and the document loaded without the unit or the bound it
//! wrote, with no diagnostic. Four classes of such a key are refused, and none is normalised:
//! one key keeps one spelling.
//!
//! - **An invisible character** ([`invisible`]). Any key of a `@graph` node, in any namespace, a
//!   `@`-keyword among them, that carries a Unicode format (`Cf`) or control (`Cc`) character
//!   ([`crate::format_controls`]): the rule a typing token (GitHub #641) and a term (GitHub #646)
//!   are held to. No reader can see `"S231:unit\u{200B}"` is not `S231:unit`.
//!   `malformed-document`. (A `@context` term whose name or IRI carries one is refused where
//!   the context is read, by [`super::merge_context_entries`].)
//! - **Letter case**. A key that is the key of a modeled property once compared without case,
//!   `malformed-document`:
//!   - the local name in a namespace the property is read in ([`case_near_miss`]: `S231:Unit`,
//!     `S231:hasunit`, `qudt:HasUnit` under a bound `qudt`, `http://data.ashrae.org/S231#MIN`);
//!   - a compact key whose prefix the `@context` does not bind and which is `S231` or `qudt` in
//!     another case ([`unbound_prefix_case`]: `s231:unit`, `QUDT:hasUnit`, a long s for the `S`);
//!   - the whole expansion ([`whole_case_near_miss`]): the namespace's path, the one part RFC
//!     3986 leaves case-sensitive, or any other part of it in another ASCII letter case, with
//!     the name in any case (`http://data.ashrae.org/s231#unit`,
//!     `http://qudt.org/schema/QUDT#hasUnit`), written as a full IRI, through a prefix or as a
//!     `@context` term. Letter case is then the only edit: the scheme is `http`, there is no
//!     port and the one separator is the namespace's.
//!
//!   JSON-LD terms are case-sensitive, so this is engine policy, as the whitespace rule is.
//! - **The namespace** ([`s231_namespace_near_miss`]). A modeled term, or a second spelling of
//!   one, in a spelling of the S231 namespace that [`namespace_near_miss`] reads as that
//!   namespace: the scheme or the host in another letter case, a default or empty port, `https:`
//!   with any of those, a missing, repeated or wrong separator, or an empty path segment
//!   (`HTTP://data.ashrae.org/S231#unit`, `http://data.ashrae.org:80/S231#hasUnit`,
//!   `http://data.ashrae.org//S231#unit`; the last since the owner ruling of 2026-12-01), the name
//!   as written or in another letter case (`HTTP://data.ashrae.org/S231#Unit`): one refusal
//!   that says both. The path in another ASCII letter case is one more such edit where another
//!   comes with it (`https://data.ashrae.org/s231#unit`, `http://data.ashrae.org:80/s231#unit`;
//!   issue #830); where none does, the expansion is the case rule's above
//!   ([`left_to_the_case_rule`]). `vocabulary-namespace-mismatch`, as the same term in the
//!   `https:` spelling already is. The QUDT schema namespace's variants are refused by
//!   [`super::unread_qudt_has_unit`], and with `hasUnit` in another letter case, in a near miss
//!   of a schema namespace or in the QUDT unit vocabulary, by [`cased_has_unit_near_qudt`], with
//!   the same refusal.
//! - **No prefix** ([`bare_modeled_name`]). A key with no `:` that is a modeled name in any
//!   letter case (`unit`, `Unit`, `MIN`) and that nothing reads: the `@context` defines no such
//!   term, and this engine reads no `@vocab`, or a term of that name binds some other IRI, which
//!   the refusal then names (issue #830). A term bound to the modeled property is that property
//!   and is read. `malformed-document`.
//!
//! What stays a pass-through key, because it is another vocabulary's or two edits away in a way
//! no rule above reads:
//!
//! - another host (`www.`), another port, user information, a percent-encoded octet and a dot
//!   segment (`http://data.ashrae.org/./S231#unit`);
//! - a namespace whose path is S231's only under a Unicode case mapping
//!   (`http://data.ashrae.org/\u{17F}231#unit`): the namespace is compared over ASCII letter
//!   case, a name over Unicode's;
//! - a case-different key under a prefix the document binds to some other namespace
//!   (`QUDT:hasUnit` with `QUDT` bound to `http://example.org/q#`), and a case-different local
//!   name in a namespace no property is read in (`ex:Unit`, `http://example.org/S231#Unit`).
//!
//! The letter case of a name is compared over Unicode's full lower and upper mappings
//! ([`char::to_lowercase`], [`char::to_uppercase`]): `ha\u{17F}Unit` (a long s), a Kelvin sign
//! for `k` and the ligature `ﬁ` for `fi` are case-only differences; `İ` for `i` is not.
//!
//! Every key of every `@graph` node comes through these checks. The invisible-character check
//! reads the key once. The case checks compare the key's local name with the 27 names in work
//! bounded by their lengths, read no more of a bound IRI than a namespace's length, and compare
//! only an expansion no longer than a namespace and [`LONGEST_CASE_VARIANT`]. The namespace check
//! reads the first [`AUTHORITY_LEAD`] bytes of the expansion and its ending, and only a key
//! under `data.ashrae.org` that ends in a modeled name in some letter case, or one that ends in
//! `hasUnit` in another case, is read whole, through the document's expansion budget.
//!
//! Every message quotes authored text as an excerpt of at most 64 bytes with each format or
//! control character escaped ([`visible`] of [`excerpt`]); the node is the subject and is not
//! repeated in the message.

use oce_diag::{DiagCode, Diagnostic, excerpt, visible};

use super::property_keys::{MODELED_TERMS, QUDT_HAS_UNIT, S231_SPELLINGS};
use super::token_expansion::Iri;
use crate::export::S231_CONTEXT_IRI;
use crate::format_controls::{describe, first_format_or_control};
use crate::namespace_near_miss::{NamespaceNearMiss, namespace_near_miss};
use crate::unit_iri::{QUDT_SCHEMA_NAMESPACES, QUDT_UNIT_NAMESPACES};

/// The bytes of an expansion the namespace check reads to judge its scheme and authority:
/// `https://data.ashrae.org` and the byte after it.
const AUTHORITY_LEAD: usize = 24;

/// The host of the S231 namespace.
const S231_HOST: &[u8] = b"data.ashrae.org";

/// The longest local name the case check compares: three bytes for each byte of the longest
/// modeled name, since a case variant of an ASCII letter is at most three bytes (U+212A).
const LONGEST_CASE_VARIANT: usize = 3 * 24;

/// Every local name a modeled property is keyed by in the S231 namespace: the modeled terms and
/// their second spellings, as written.
fn s231_names() -> impl Iterator<Item = &'static str> {
    MODELED_TERMS
        .into_iter()
        .chain(S231_SPELLINGS.into_iter().map(|(written, _)| written))
}

/// Authored text as a message quotes it.
fn quoted(text: &str) -> String {
    visible(&excerpt(text)).into_owned()
}

/// The first format or control character of the key `key`, if it carries one.
pub(super) fn invisible(key: &str) -> Option<char> {
    first_format_or_control(key)
}

/// The refusal of the key `key` on the node `subject` for carrying `found`.
pub(super) fn invisible_refusal(key: &str, found: char, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` carries {}, which no reader can see; write the key without format \
             or control characters",
            quoted(key),
            describe(found)
        ),
    )
    .with_subject(subject.to_owned())
}

/// Whether `found` and `name` are equal once letter case is ignored, and not equal as written.
///
/// Two texts are equal without case when their lowercase forms are the same or their uppercase
/// forms are, under Unicode's full case mappings ([`char::to_lowercase`], [`char::to_uppercase`]):
/// the long s, the Kelvin sign and the dotless i are a cased `s`, `k` and `i`, and the ligature
/// `ﬁ`, whose uppercase is `FI`, is a cased `fi`. A letter neither mapping takes to the ASCII
/// one (`İ`, whose lowercase is `i` and a combining dot) is another letter.
pub(super) fn differs_in_case_only(found: impl Iterator<Item = char> + Clone, name: &str) -> bool {
    if found.clone().eq(name.chars()) {
        return false;
    }
    found
        .clone()
        .flat_map(char::to_lowercase)
        .eq(name.chars().flat_map(char::to_lowercase))
        || found
            .flat_map(char::to_uppercase)
            .eq(name.chars().flat_map(char::to_uppercase))
}

/// Whether `found` is `name` as written or in another letter case.
fn is_in_any_case(found: impl Iterator<Item = char> + Clone, name: &str) -> bool {
    found.clone().eq(name.chars()) || differs_in_case_only(found, name)
}

/// Whether the expansion `iri` ends in `name`, as written or in another letter case. The
/// expansion is read from its end, no further than a case variant of `name` reaches.
fn ends_in_any_case(iri: Iri<'_>, name: &str) -> bool {
    fn starts_with(
        mut found: impl Iterator<Item = char>,
        name: impl Iterator<Item = char>,
    ) -> bool {
        name.into_iter().all(|c| found.next() == Some(c))
    }
    let found = iri.chars().rev();
    let name = name.chars().rev();
    starts_with(
        found.clone().flat_map(|c| c.to_lowercase().rev()),
        name.clone().flat_map(|c| c.to_lowercase().rev()),
    ) || starts_with(
        found.flat_map(|c| c.to_uppercase().rev()),
        name.flat_map(|c| c.to_uppercase().rev()),
    )
}

/// The characters of `iri` after `namespace`, when `iri` starts with `namespace` once ASCII
/// letter case is ignored and is no more than [`LONGEST_CASE_VARIANT`] bytes longer. Work is
/// linear in `namespace`, an ASCII constant.
fn after_namespace_in_any_case<'a>(
    iri: Iri<'a>,
    namespace: &str,
) -> Option<impl Iterator<Item = char> + Clone + 'a> {
    if iri.len() > namespace.len() + LONGEST_CASE_VARIANT {
        return None;
    }
    let mut chars = iri.chars();
    for expected in namespace.chars() {
        if !chars.next()?.eq_ignore_ascii_case(&expected) {
            return None;
        }
    }
    Some(chars)
}

/// The key of a modeled property that `key` is once the letter case of its local name is
/// ignored, as a document writes it (`S231:unit`, `qudt:hasUnit`), or `None` when it is none or
/// is one as written. The namespace is the one the property is read in, as written.
///
/// `iri` is the key's expansion, the key itself when it was kept as written (`verbatim`).
pub(super) fn case_near_miss(key: &str, iri: Iri<'_>, verbatim: bool) -> Option<String> {
    let s231 = |local: Iri<'_>| {
        (local.len() <= LONGEST_CASE_VARIANT)
            .then(|| s231_names().find(|name| differs_in_case_only(local.chars(), name)))
            .flatten()
            .map(|name| format!("S231:{name}"))
    };
    let qudt = |local: Iri<'_>| {
        (local.len() <= LONGEST_CASE_VARIANT && differs_in_case_only(local.chars(), QUDT_HAS_UNIT))
            .then(|| format!("qudt:{QUDT_HAS_UNIT}"))
    };
    // A literal `S231:` reads in the S231 namespace whatever the document binds.
    if let Some(local) = key.strip_prefix("S231:") {
        return s231(Iri::whole(local));
    }
    if let Some(local) = iri.strip_prefix(S231_CONTEXT_IRI) {
        return s231(local);
    }
    if let Some(local) = QUDT_SCHEMA_NAMESPACES
        .iter()
        .find_map(|namespace| iri.strip_prefix(namespace))
    {
        return qudt(local);
    }
    // A compact key kept as written is under a prefix the `@context` does not bind.
    if verbatim {
        unbound_prefix_case(key)
    } else {
        None
    }
}

/// The key of a modeled property that the compact key `key` is once the letter case of its
/// prefix, and of its local name, is ignored, or `None`. The caller has found that the
/// `@context` does not bind the prefix: `s231:unit`, `QUDT:hasUnit`, `\u{17F}231:Unit`.
/// `qudt:hasUnit` itself, unbound, is the missing binding [`super::unread_qudt_has_unit`]
/// refuses, and is `None` here.
pub(super) fn unbound_prefix_case(key: &str) -> Option<String> {
    let (prefix, local) = key.split_once(':')?;
    if local.len() > LONGEST_CASE_VARIANT {
        return None;
    }
    if differs_in_case_only(prefix.chars(), "S231") {
        return s231_names()
            .find(|name| is_in_any_case(local.chars(), name))
            .map(|name| format!("S231:{name}"));
    }
    let case_only = if prefix == "qudt" {
        differs_in_case_only(local.chars(), QUDT_HAS_UNIT)
    } else {
        differs_in_case_only(prefix.chars(), "qudt") && is_in_any_case(local.chars(), QUDT_HAS_UNIT)
    };
    case_only.then(|| format!("qudt:{QUDT_HAS_UNIT}"))
}

/// The key of a modeled property that the whole expansion `iri` is once letter case is ignored,
/// or `None`: the S231 namespace or a QUDT schema namespace in any ASCII letter case (its scheme,
/// host or path), followed by a modeled name, or `hasUnit`, in any letter case
/// (`http://data.ashrae.org/s231#unit`, `HTTP://data.ashrae.org/s231#Min`,
/// `http://qudt.org/Schema/qudt#hasunit`).
///
/// The caller asks this last: of an expansion that is no modeled key as written, and that
/// [`s231_namespace_near_miss`] and [`super::unread_qudt_has_unit`] have not refused for its
/// namespace. Only an expansion no longer than the namespace and [`LONGEST_CASE_VARIANT`] is
/// compared, in place.
pub(super) fn whole_case_near_miss(iri: Iri<'_>) -> Option<String> {
    if let Some(local) = after_namespace_in_any_case(iri, S231_CONTEXT_IRI) {
        return s231_names()
            .find(|name| is_in_any_case(local.clone(), name))
            .map(|name| format!("S231:{name}"));
    }
    QUDT_SCHEMA_NAMESPACES
        .iter()
        .filter_map(|namespace| after_namespace_in_any_case(iri, namespace))
        .any(|local| is_in_any_case(local, QUDT_HAS_UNIT))
        .then(|| format!("qudt:{QUDT_HAS_UNIT}"))
}

/// The refusal of the key `key` on the node `subject`, whose expansion is that of `modeled` once
/// letter case is ignored ([`whole_case_near_miss`]).
pub(super) fn expansion_case_refusal(key: &str, modeled: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` is, once expanded, the IRI of `{modeled}`, the key of a modeled \
             property, in another letter case; an IRI is read in its exact case, so what the key \
             carries would be left unread; write it as `{modeled}`",
            quoted(key)
        ),
    )
    .with_subject(subject.to_owned())
}

/// The namespace, as written, of the expanded key `iri` when it is `hasUnit` in another letter
/// case in a near miss of a QUDT schema namespace (`https://qudt.org/schema/qudt#HasUnit`), or in
/// the QUDT unit vocabulary or a near miss of it (`http://qudt.org/vocab/unit/HasUnit`, issue
/// #830), an escaped excerpt; `None` otherwise. The namespace's path may be in another letter case
/// too, unless that is the only edit ([`left_to_the_case_rule`]). The caller has found that `iri`
/// is no such key in a schema namespace as written ([`case_near_miss`]). At most four near-miss
/// checks, each linear in `iri`.
pub(super) fn cased_has_unit_near_qudt(iri: &str) -> Option<String> {
    QUDT_SCHEMA_NAMESPACES
        .into_iter()
        .chain(QUDT_UNIT_NAMESPACES)
        .filter_map(|namespace| namespace_near_miss(iri, namespace))
        .find(|miss| {
            miss.local.len() <= LONGEST_CASE_VARIANT
                && differs_in_case_only(miss.local.chars(), QUDT_HAS_UNIT)
        })
        .filter(|miss| !left_to_the_case_rule(miss, iri))
        .map(|miss| quoted(miss.written))
}

/// Whether the near miss `miss` of the expanded key `iri` is the case rule's and not a namespace
/// rule's: its path is the namespace's in another letter case and no edit but letter case comes
/// with it, so the whole expansion is a modeled key's in another case ([`whole_case_near_miss`],
/// `malformed-document`). A path in another case together with another edit (`https:`, a port,
/// a separator) is a near miss of the namespace (issue #830). One comparison no longer than a
/// namespace and [`LONGEST_CASE_VARIANT`], made only for a path in another case.
pub(super) fn left_to_the_case_rule(miss: &NamespaceNearMiss<'_>, iri: &str) -> bool {
    miss.path_cased && whole_case_near_miss(Iri::whole(iri)).is_some()
}

/// Whether the expansion `iri` ends in `hasUnit` in another letter case, and not as written.
pub(super) fn ends_in_cased_has_unit(iri: Iri<'_>) -> bool {
    !iri.ends_with(QUDT_HAS_UNIT) && ends_in_any_case(iri, QUDT_HAS_UNIT)
}

/// The modeled name that the key `key` is, as written or in another letter case, when it has no
/// prefix: `unit`, `Unit`, `MIN`. `None` for a key with a `:` and for any other name.
///
/// The caller has found that `key` is read as no modeled property and refused by no other rule:
/// either the `@context` defines no such term, and this engine reads no `@vocab`, so the key has
/// no expansion; or a term of that name binds some other IRI. Either way what the key carries
/// would be left unread.
pub(super) fn bare_modeled_name(key: &str) -> Option<&'static str> {
    if key.contains(':') || key.len() > LONGEST_CASE_VARIANT {
        return None;
    }
    s231_names().find(|name| is_in_any_case(key.chars(), name))
}

/// The refusal of the key `key` on the node `subject`, which has no prefix and is the modeled
/// name `name` in some letter case. `binding` is what the `@context` term of that name binds,
/// where one does: the refusal then quotes it, in at most 64 bytes, and does not tell the author
/// only to write the modeled term they may not have meant (issue #830).
pub(super) fn bare_refusal(
    key: &str,
    name: &str,
    binding: Option<&str>,
    subject: &str,
) -> Diagnostic {
    let key = quoted(key);
    let message = match binding.map(quoted) {
        None => format!(
            "property key `{key}` has no prefix, and no `@context` term of that name binds a \
             modeled property, so what it carries would be left unread; it is the modeled term \
             `{name}` without its namespace; write it as `S231:{name}`"
        ),
        Some(binding) => format!(
            "property key `{key}` has no prefix and is the `@context` term that binds \
             `{binding}`, which is no modeled property, while the key is the modeled term \
             `{name}` in some letter case; such a key is not read, so what it carries would be \
             left unread; write `S231:{name}` for the modeled property, or the bound one with a \
             prefix or as its full IRI"
        ),
    };
    Diagnostic::error(DiagCode::MalformedDocument, message).with_subject(subject.to_owned())
}

/// What a key with no prefix that is the modeled name `name` is, for the message of a key that
/// is one only once its surrounding whitespace is trimmed; `binding` as for [`bare_refusal`].
pub(super) fn bare_described(name: &str, binding: Option<&str>) -> String {
    match binding.map(quoted) {
        None => format!("it is the modeled term `{name}` without its namespace"),
        Some(binding) => format!(
            "it is the `@context` term that binds `{binding}`, and the modeled term `{name}` in \
             some letter case"
        ),
    }
}

/// The refusal of the key `key` on the node `subject`, which is `modeled` once letter case is
/// ignored.
pub(super) fn case_refusal(key: &str, modeled: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` differs only in letter case from `{modeled}`, the key of a modeled \
             property; a key is read in its exact case, so what it carries would be left unread; \
             write it as `{modeled}`",
            quoted(key)
        ),
    )
    .with_subject(subject.to_owned())
}

/// Whether the expansion `iri` could be a modeled name in a near miss of the S231 namespace,
/// judged without reading it whole: its scheme is `http` or `https` and its host the S231 host,
/// each in any letter case, and it ends in a modeled name in any letter case. Only such a key is
/// joined for
/// [`s231_namespace_near_miss`].
pub(super) fn may_miss_s231_namespace(iri: Iri<'_>) -> bool {
    under_s231_host(iri) && s231_names().any(|name| ends_in_any_case(iri, name))
}

/// Whether the expansion `iri` begins with the scheme `http` or `https` and the S231 host, each
/// in any letter case, judged on its first [`AUTHORITY_LEAD`] bytes without reading it whole: only
/// such an IRI can be a near miss of the S231 namespace.
pub(super) fn under_s231_host(iri: Iri<'_>) -> bool {
    let (lead, held) = iri.lead::<AUTHORITY_LEAD>();
    let lead = &lead[..held];
    let after_scheme = [&b"http://"[..], &b"https://"[..]]
        .into_iter()
        .find_map(|scheme| {
            let (found, rest) = lead.split_at_checked(scheme.len())?;
            found.eq_ignore_ascii_case(scheme).then_some(rest)
        });
    let Some(rest) = after_scheme else {
        return false;
    };
    let Some((host, after)) = rest.split_at_checked(S231_HOST.len()) else {
        return false;
    };
    host.eq_ignore_ascii_case(S231_HOST) && matches!(after.first(), None | Some(b':' | b'/' | b'#'))
}

/// A modeled name keyed in a near miss of the S231 namespace.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct NamespaceMiss {
    /// The modeled name.
    pub(super) name: &'static str,
    /// Whether the key writes the name in another letter case as well.
    pub(super) cased: bool,
    /// The namespace as the key's expansion writes it, an escaped excerpt.
    pub(super) written: String,
}

/// How the expanded key `iri` names a modeled property in a near miss of the S231 namespace, or
/// `None` when it does not: when it is in the namespace as written, when its local name is no
/// modeled name in any letter case, and when it is anywhere else. The namespace's path may be in
/// another ASCII letter case too, unless that is the only edit ([`left_to_the_case_rule`]).
pub(super) fn s231_namespace_near_miss(iri: &str) -> Option<NamespaceMiss> {
    let miss = namespace_near_miss(iri, S231_CONTEXT_IRI)?;
    if miss.local.len() > LONGEST_CASE_VARIANT || left_to_the_case_rule(&miss, iri) {
        return None;
    }
    let name = s231_names().find(|name| is_in_any_case(miss.local.chars(), name))?;
    Some(NamespaceMiss {
        name,
        cased: miss.local != name,
        written: quoted(miss.written),
    })
}

impl NamespaceMiss {
    /// What the key is, for a message: the modeled term and the namespace it is written in.
    pub(super) fn described(&self) -> String {
        let Self {
            name,
            cased,
            written,
        } = self;
        let case = if *cased {
            ", written in another letter case,"
        } else {
            ""
        };
        format!("names the modeled term `{name}`{case} in `{written}`")
    }

    /// The refusal of the key `key`, as written, on the node `subject`.
    pub(super) fn refusal(&self, key: &str, subject: &str) -> Diagnostic {
        Diagnostic::error(
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "property `{}` {}; the S231 vocabulary is read only in `{S231_CONTEXT_IRI}`; \
                 write it as `S231:{}`",
                quoted(key),
                self.described(),
                self.name
            ),
        )
        .with_subject(subject.to_owned())
    }
}

/// The refusal of the key `key` on the node `subject`, which is a refused key of this module
/// only once its surrounding whitespace is trimmed: `malformed-document`, as every whitespace
/// near miss of a key is. `without` says what the trimmed key is.
pub(super) fn whitespace_refusal(key: &str, without: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` carries surrounding whitespace; without it, {without}, which is \
             not read either; write the modeled key exactly",
            quoted(key)
        ),
    )
    .with_subject(subject.to_owned())
}

#[cfg(test)]
#[path = "unread_modeled_key_tests.rs"]
mod tests;
