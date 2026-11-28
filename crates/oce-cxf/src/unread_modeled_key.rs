//! A key one edit from a modeled property that reading does not reach, and its refusal (issue
//! #691; owner ruling of 2026-11-28).
//!
//! A key is a modeled property only when its expanded IRI is `<namespace><term>` byte for byte
//! ([`super::property_keys`]). A key one edit from that is "another vocabulary's" to the reader:
//! it stayed in the pass-through map and the document loaded without the unit or the bound it
//! wrote, with no diagnostic. Three classes of such a key are refused, and none is normalised:
//! one key keeps one spelling.
//!
//! - **An invisible character** ([`invisible`]). Any key of a `@graph` node, in any namespace, a
//!   `@`-keyword among them, that carries a Unicode format (`Cf`) or control (`Cc`) character
//!   ([`crate::format_controls`]): the rule a typing token (GitHub #641) and a term (GitHub #646)
//!   are held to. No reader can see `"S231:unit\u{200B}"` is not `S231:unit`.
//!   `malformed-document`.
//! - **Letter case** ([`case_near_miss`]). A key that is the key of a modeled property once
//!   compared without case: the local name in a namespace the property is read in (`S231:Unit`,
//!   `S231:hasunit`, `qudt:HasUnit` under a bound `qudt`, `http://data.ashrae.org/S231#MIN`), or
//!   a compact key whose prefix the `@context` does not bind and which is `S231` or `qudt` in
//!   another case (`s231:unit`, `QUDT:hasUnit`). JSON-LD terms are case-sensitive, so this is
//!   engine policy, as the whitespace rule is. `malformed-document`.
//! - **The namespace** ([`s231_namespace_near_miss`]). A modeled term, or a second spelling of
//!   one, in a spelling of the S231 namespace that [`namespace_near_miss`] reads as that
//!   namespace: the scheme or the host in another letter case, a default or empty port, `https:`
//!   with any of those, or a missing, repeated or wrong separator
//!   (`HTTP://data.ashrae.org/S231#unit`, `http://data.ashrae.org:80/S231#hasUnit`).
//!   `vocabulary-namespace-mismatch`, as the same term in the `https:` spelling already is. The
//!   QUDT schema namespace's variants are refused by [`super::unread_qudt_has_unit`].
//!
//! What stays a pass-through key, because RFC 3986 does not read it as the same namespace or
//! because it is two edits away:
//!
//! - a path in another letter case (`http://data.ashrae.org/s231#unit`), another host
//!   (`www.`), another port, user information and a percent-encoded octet;
//! - a case-different key under a prefix the document binds to some other namespace
//!   (`QUDT:hasUnit` with `QUDT` bound to `http://example.org/q#`), and a case-different local
//!   name in a namespace no property is read in;
//! - a near-miss namespace together with a case-different local name.
//!
//! Letter case is compared over Unicode's simple lower and upper mappings, so `ha\u{17F}Unit`
//! (a long s) and a Kelvin sign for `k` are case-only differences too.
//!
//! Every key of every `@graph` node comes through these checks. The invisible-character check
//! reads the key once. The case check compares the key's local name with the 27 names in work
//! bounded by their lengths, and reads no more of a bound IRI than a namespace's length. The
//! namespace check reads the first [`AUTHORITY_LEAD`] bytes of the expansion and its ending, and
//! only a key under `data.ashrae.org` that ends in a modeled name is read whole.
//!
//! Every message quotes authored text as an excerpt of at most 64 bytes with each format or
//! control character escaped ([`visible`] of [`excerpt`]); the node is the subject and is not
//! repeated in the message.

use oce_diag::{DiagCode, Diagnostic, excerpt, visible};

use super::property_keys::{MODELED_TERMS, QUDT_HAS_UNIT, S231_SPELLINGS};
use super::token_expansion::Iri;
use crate::export::S231_CONTEXT_IRI;
use crate::format_controls::{describe, first_format_or_control};
use crate::namespace_near_miss::namespace_near_miss;
use crate::unit_iri::QUDT_SCHEMA_NAMESPACES;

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
fn differs_in_case_only(found: impl Iterator<Item = char> + Clone, name: &str) -> bool {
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

/// The key of a modeled property that `key` is once letter case is ignored, as a document writes
/// it (`S231:unit`, `qudt:hasUnit`), or `None` when it is none or is one as written.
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
    if !verbatim {
        return None;
    }
    let (prefix, local) = key.split_once(':')?;
    let exact_or_case =
        |local: &str, name: &str| local == name || differs_in_case_only(local.chars(), name);
    if local.len() > LONGEST_CASE_VARIANT {
        return None;
    }
    if prefix != "S231" && prefix.eq_ignore_ascii_case("S231") {
        return s231_names()
            .find(|name| exact_or_case(local, name))
            .map(|name| format!("S231:{name}"));
    }
    if prefix.eq_ignore_ascii_case("qudt") {
        // `qudt:hasUnit` itself, unbound, is the missing binding `unread_qudt_has_unit` refuses.
        let case_only = if prefix == "qudt" {
            differs_in_case_only(local.chars(), QUDT_HAS_UNIT)
        } else {
            exact_or_case(local, QUDT_HAS_UNIT)
        };
        return case_only.then(|| format!("qudt:{QUDT_HAS_UNIT}"));
    }
    None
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
/// each in any letter case, and it ends in a modeled name. Only such a key is joined for
/// [`s231_namespace_near_miss`].
pub(super) fn may_miss_s231_namespace(iri: Iri<'_>) -> bool {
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
    host.eq_ignore_ascii_case(S231_HOST)
        && matches!(after.first(), None | Some(b':' | b'/' | b'#'))
        && s231_names().any(|name| iri.ends_with(name))
}

/// A modeled name keyed in a near miss of the S231 namespace.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct NamespaceMiss {
    /// The modeled name, as the key writes it after the namespace.
    pub(super) name: &'static str,
    /// The namespace as the key's expansion writes it, an escaped excerpt.
    pub(super) written: String,
}

/// How the expanded key `iri` names a modeled property in a near miss of the S231 namespace, or
/// `None` when it does not: when it is in the namespace as written, when its local name is no
/// modeled name in its exact case, and when it is anywhere else.
pub(super) fn s231_namespace_near_miss(iri: &str) -> Option<NamespaceMiss> {
    let miss = namespace_near_miss(iri, S231_CONTEXT_IRI)?;
    let name = s231_names().find(|name| miss.local == *name)?;
    Some(NamespaceMiss {
        name,
        written: quoted(miss.written),
    })
}

impl NamespaceMiss {
    /// The refusal of the key `key`, as written, on the node `subject`.
    pub(super) fn refusal(&self, key: &str, subject: &str) -> Diagnostic {
        let Self { name, written } = self;
        Diagnostic::error(
            DiagCode::VocabularyNamespaceMismatch,
            format!(
                "property `{}` names the modeled term `{name}` in `{written}`; the S231 vocabulary \
                 is read only in `{S231_CONTEXT_IRI}`; write it as `S231:{name}`",
                quoted(key)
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
