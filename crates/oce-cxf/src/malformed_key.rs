//! A property key whose spelling is malformed: an empty prefix, or whitespace inside it (issue
//! #830 item 3; owner ruling of 2026-12-01).
//!
//! JSON-LD reads `:unit` as no compact IRI (no `@context` term may be empty, so the prefix names
//! nothing), and no IRI and no compact IRI holds whitespace. Each such key was "another
//! vocabulary's" to every reader: it stayed in the pass-through map, and a document that wrote
//! `":unit": "K"`, `"S231: unit": "K"` or `"S231 :unit": "K"` loaded without the unit it declared,
//! with no diagnostic. Each is refused now, `malformed-document`, one refusal a key, and neither is
//! normalised: one key keeps one spelling.
//!
//! - **An empty prefix** ([`empty_prefix_name`]): a key that is `:` and then a modeled name in any
//!   letter case (`:unit`, `:Min`, `:hasUnit`). It is the bare modeled name of issue #691 with an
//!   empty prefix before it, and is refused where that one is: when nothing reads the key, so a
//!   `@context` term of exactly that spelling bound to the modeled property is that property.
//! - **Whitespace inside** ([`without_whitespace`]): a key that still holds whitespace once its
//!   surrounding whitespace is trimmed, and that, read with all of its whitespace removed, is a
//!   modeled key or a key refused as one edit from a modeled property
//!   ([`super::unread_modeled_key`], [`super::unread_qudt_has_unit`], the foreign namespaces, an
//!   empty prefix): `S231: unit`, `S231 :unit`, `qudt: hasUnit`, `S231:Un it` (whitespace and
//!   letter case), `: unit`. Whitespace is what [`char::is_whitespace`] matches, a no-break space
//!   and a line separator among them; a tab or a line break inside a key carries a control
//!   character too, and is refused for that first.
//!
//! A key that is none of these passes through as before: an empty-prefix key that names no
//! modeled property (`:note`), and a key with whitespace that is no modeled key or near miss
//! without it either (a vendor's `ex:my label`), are another vocabulary's, as a bare `note` is.
//! A key read as written is never refused here: a `@context` term of exactly that spelling that
//! binds a modeled property is that property, whitespace and all.
//!
//! A key with surrounding whitespace too is the whitespace near miss of [`super::property_keys`]
//! and is refused once, as such, saying what the trimmed key is.
//!
//! Cost: a key is judged here only when no other rule read or refused it. The empty-prefix check
//! compares the key's name with the 27 modeled names, in work bounded by their lengths. A key
//! with whitespace inside is copied once without it, a copy of the document's own text no longer
//! than the key, and the copy is read as every key is: in place, and joined only through the
//! document's expansion budget where a near-miss check needs it whole.
//!
//! Every message quotes the key as an excerpt of at most 64 bytes with each format or control
//! character escaped ([`visible`] of [`excerpt`]); the node is the subject and is not repeated.

use oce_diag::{DiagCode, Diagnostic, excerpt, visible};

use super::unread_modeled_key::bare_modeled_name;

/// Authored text as a message quotes it.
fn quoted(text: &str) -> String {
    visible(&excerpt(text)).into_owned()
}

/// The modeled name that the key `key` is after an empty prefix (`:unit`, `:Min`), as written or
/// in another letter case; `None` for any other key.
pub(super) fn empty_prefix_name(key: &str) -> Option<&'static str> {
    bare_modeled_name(key.strip_prefix(':')?)
}

/// The key `key` with every whitespace character removed, when it holds one; `None` when it holds
/// none. The copy is never longer than the key.
pub(super) fn without_whitespace(key: &str) -> Option<String> {
    key.contains(char::is_whitespace)
        .then(|| key.chars().filter(|c| !c.is_whitespace()).collect())
}

/// What a key with an empty prefix that is the modeled name `name` is, for a message.
pub(super) fn empty_prefix_described(name: &str) -> String {
    format!("it has an empty prefix and is the modeled term `{name}` with nothing before its `:`")
}

/// The refusal of the key `key` on the node `subject`, an empty prefix before the modeled name
/// `name`.
pub(super) fn empty_prefix_refusal(key: &str, name: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` has an empty prefix, so it is read as no modeled property and what \
             it carries would be left unread; it is the modeled term `{name}` with nothing before \
             its `:`; write it as `S231:{name}`",
            quoted(key)
        ),
    )
    .with_subject(subject.to_owned())
}

/// The refusal of the key `key` on the node `subject`, which holds whitespace inside it and is,
/// without that whitespace, what `without` says. `write` is the spelling to write, where one key
/// is meant.
pub(super) fn inner_whitespace_refusal(
    key: &str,
    without: &str,
    write: Option<&str>,
    subject: &str,
) -> Diagnostic {
    let advice = write.map_or_else(
        || "write the modeled key exactly, with no whitespace".to_owned(),
        |key| format!("write it as `{key}`"),
    );
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` holds whitespace inside it, so it is read as no modeled property \
             and what it carries would be left unread; without that whitespace, {without}; \
             {advice}",
            quoted(key)
        ),
    )
    .with_subject(subject.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_prefix_before_a_modeled_name_in_any_case_is_found() {
        for (key, name) in [
            (":unit", "unit"),
            (":Unit", "unit"),
            (":MIN", "min"),
            (":hasUnit", "hasUnit"),
            (":hasDisplayUnit", "hasDisplayUnit"),
            (":isOfDataType", "isOfDataType"),
        ] {
            assert_eq!(empty_prefix_name(key), Some(name), "{key}");
        }
        for key in [
            "unit",
            "S231:unit",
            ":note",
            "::unit",
            ": unit",
            ":unit ",
            ":",
            "",
            "x:unit",
            ":units",
        ] {
            assert_eq!(empty_prefix_name(key), None, "{key:?}");
        }
    }

    #[test]
    fn whitespace_is_removed_wherever_it_stands_and_a_key_without_any_is_not_copied() {
        for (key, compact) in [
            ("S231: unit", "S231:unit"),
            ("S231 :unit", "S231:unit"),
            ("S231 : unit", "S231:unit"),
            ("S231:un it", "S231:unit"),
            ("S231:\u{a0}unit", "S231:unit"),
            ("S231:\u{2028}unit", "S231:unit"),
            (": unit", ":unit"),
            ("a b\tc", "abc"),
        ] {
            assert_eq!(without_whitespace(key).as_deref(), Some(compact), "{key:?}");
        }
        for key in ["S231:unit", ":unit", "", "S231:\u{200b}unit"] {
            assert_eq!(without_whitespace(key), None, "{key:?}");
        }
    }

    #[test]
    fn each_refusal_quotes_the_key_bounded_and_escaped() {
        let long = format!("S231: unit{}", "x".repeat(200));
        let refused = inner_whitespace_refusal(&long, "it is long", None, "urn:n");
        assert_eq!(refused.code, DiagCode::MalformedDocument);
        assert_eq!(refused.subject.as_deref(), Some("urn:n"));
        assert!(refused.message.contains(&format!("`{}…`", &long[..64])));
        assert!(!refused.message.contains(&long[..80]));
        let refused = empty_prefix_refusal(":unit\u{200b}", "unit", "urn:n");
        assert!(
            refused.message.contains("`:unit\\u{200B}`"),
            "{}",
            refused.message
        );
    }
}
