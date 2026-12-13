//! A property key whose spelling is malformed: an empty prefix, a doubled colon after a prefix the
//! engine knows, or whitespace inside it (issue #830 item 3; owner rulings of 2026-12-01).
//!
//! JSON-LD reads `:unit` as no compact IRI (no `@context` term may be empty, so the prefix names
//! nothing), `S231::unit` as the term `:unit` of the S231 vocabulary, which it does not have, and
//! no IRI and no compact IRI holds whitespace. Each such key was "another vocabulary's" to every
//! reader: it stayed in the pass-through map, and a document that wrote `":unit": "K"`,
//! `"S231: unit": "K"` or `"S231 :unit": "K"` loaded without the unit it declared, with no
//! diagnostic. Each is refused now, `malformed-document`, one refusal a key, and none is
//! normalised: one key keeps one spelling.
//!
//! - **An empty prefix** ([`colon_defect`]): every key that begins with `:`, whatever follows
//!   (`:unit`, `:note`, `:x`, `:`, `::unit`, `:unit:`; the owner's ruling "refuse every one").
//!   It is judged before the key is expanded, so no `@context` term reads it.
//! - **A doubled colon after a known prefix** ([`colon_defect`]): a key that is `S231` or `qudt`
//!   in any ASCII case, or a
//!   prefix the `@context` binds, then `::` (`S231::unit`, `qudt::hasUnit`). A key whose prefix
//!   is none of these is an IRI of that scheme (`ex::note` with no `ex` binding), and passes
//!   through as before.
//!
//!   The message says what the key is; only where what follows the colons is a modeled name, in
//!   any letter case, does it offer the spelling to write (`S231:<name>`). After another
//!   bound prefix it advises a single colon instead.
//! - **Whitespace inside** ([`without_whitespace`]): a key that still holds whitespace once its
//!   surrounding whitespace is trimmed, and that, read with all of its whitespace removed, is a
//!   modeled key or a key refused as one edit from a modeled property
//!   ([`super::unread_modeled_key`], [`super::unread_qudt_has_unit`], the foreign namespaces, a
//!   colon defect): `S231: unit`, `S231 :unit`, `qudt: hasUnit`, `S231:Un it` (whitespace and
//!   letter case). Whitespace is what [`char::is_whitespace`] matches, a no-break space and a line
//!   separator among them; a tab or a line break inside a key carries a control character too,
//!   and is refused for that first. Where the key as written is itself a `@context` term, the
//!   message names what the term binds and does not advise the S231 spelling.
//!
//! A key with whitespace that is no modeled key or near miss without it either (a vendor's
//! `ex:my label`) is another vocabulary's and passes through, as does a key with one colon after
//! a prefix the engine does not read (`ex:note`). A key with whitespace read as written is never
//! refused here: a `@context` term of exactly that spelling that binds a modeled property is that
//! property, whitespace and all.
//!
//! A key with surrounding whitespace too is the whitespace near miss of [`super::property_keys`]
//! and is refused once, as such, saying what the trimmed key is.
//!
//! Cost: the colon check reads the key to its first `:`, looks its prefix up in the `@context`
//! once, and compares what follows the colons with the 27 modeled names, in work bounded by their
//! lengths; it allocates only the prefix of a refused key. A key with whitespace inside is judged
//! only when no other rule read or refused it: it is copied once without its whitespace, a copy
//! of the document's own text no longer than the key, and the copy is read as every key is: in
//! place, and joined only through the document's expansion budget where a near-miss check needs
//! it whole.
//!
//! A malformed colon spelling is quoted as unrecognised key text ([`quoted`], 64 bytes).
//! A whitespace defect in a `scheme://` spelling uses the IRI limit
//! ([`crate::excerpt::quoted_key`], 512 bytes). Both escape controls and format characters;
//! the node is the subject and is not repeated.

use crate::excerpt::quoted;
use oce_diag::{DiagCode, Diagnostic};

use super::unread_modeled_key::bare_modeled_name;

pub(super) fn non_ascii_refusal(key: &str, found: char, subject: &str) -> Diagnostic {
    use std::fmt::Write;
    let mut shown = String::new();
    for c in crate::excerpt::quoted_key(key).chars() {
        if c.is_ascii() || c == '…' {
            shown.push(c);
        } else {
            let _ = write!(shown, "\\u{{{:04X}}}", u32::from(c));
        }
    }
    Diagnostic::error(DiagCode::MalformedDocument, format!(
        "property key `{shown}` has a non-ASCII local name (\\u{{{:04X}}}); write the local name in ASCII",
        u32::from(found)
    )).with_subject(subject.to_owned())
}

pub(super) fn punctuation_refusal(key: &str, name: &str, subject: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` adds punctuation to a modeled property; write it as `S231:{name}`",
            crate::excerpt::quoted_key(key)
        ),
    )
    .with_subject(subject.to_owned())
}

/// A colon that leaves a key no vocabulary to be read in.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ColonDefect {
    /// The key begins with `:`. Holds the modeled name that what follows its leading colons is,
    /// in any letter case, where it is one.
    EmptyPrefix(Option<&'static str>),
    /// The key is a known prefix and `::`. Holds the prefix, and the modeled name that what
    /// follows the colons is, where it is one.
    DoubledColon(String, Option<&'static str>),
}

/// The colon defect of the key `key`, if it has one: an empty prefix, whatever follows it, or a
/// doubled colon after `S231`, `qudt` or a prefix `bound` says the `@context` binds. Reads the
/// key to its first `:` and asks `bound` at most once.
pub(super) fn colon_defect(key: &str, bound: impl Fn(&str) -> bool) -> Option<ColonDefect> {
    if key.starts_with(':') {
        let name = bare_modeled_name(key.trim_start_matches(':'));
        return Some(ColonDefect::EmptyPrefix(name));
    }
    let (prefix, rest) = key.split_once(':')?;
    let rest = rest.strip_prefix(':')?;
    let known = prefix.eq_ignore_ascii_case("S231") || prefix.eq_ignore_ascii_case("qudt");
    (known || bound(prefix)).then(|| {
        let name = bare_modeled_name(rest.trim_start_matches(':')).filter(|_| known);
        ColonDefect::DoubledColon(prefix.to_owned(), name)
    })
}

impl ColonDefect {
    /// The modeled name what follows the colons is, where it is one.
    fn name(&self) -> Option<&'static str> {
        match self {
            Self::EmptyPrefix(name) | Self::DoubledColon(_, name) => *name,
        }
    }

    /// What a key with this defect is, for a message; `key` is the key it was found in.
    pub(super) fn described(&self, key: &str) -> String {
        let (what, without) = match self {
            Self::EmptyPrefix(_) => {
                let colons = if key.starts_with("::") {
                    "its leading colons"
                } else {
                    "its leading colon"
                };
                (
                    "it has an empty prefix, which names no vocabulary".to_owned(),
                    colons,
                )
            }
            Self::DoubledColon(prefix, _) => (
                format!(
                    "it has a doubled colon after the prefix `{}`, so what follows names no term",
                    quoted(prefix)
                ),
                if key
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with(":::"))
                {
                    "the extra colons"
                } else {
                    "the extra colon"
                },
            ),
        };
        match self.name() {
            Some(name) => format!("{what}; without {without} it is the modeled term `{name}`"),
            None if matches!(self, Self::DoubledColon(..)) => {
                format!("{what}; use a single colon after the prefix")
            }
            None => what,
        }
    }

    /// The key to write in place of a key with this defect: `S231:<name>` where what follows the
    /// colons is a modeled name, and none otherwise.
    pub(super) fn write(&self) -> Option<String> {
        self.name().map(|name| format!("S231:{name}"))
    }
}

/// The key `key` with every whitespace character removed, when it holds one; `None` when it holds
/// none. The copy is never longer than the key.
pub(super) fn without_whitespace(key: &str) -> Option<String> {
    key.contains(char::is_whitespace)
        .then(|| key.chars().filter(|c| !c.is_whitespace()).collect())
}

/// The refusal of the key `key` on the node `subject`, which has the colon defect `defect`: what
/// the key is, and the key to write only where what follows the colons is a modeled name.
pub(super) fn colon_refusal(key: &str, defect: &ColonDefect, subject: &str) -> Diagnostic {
    let advice = defect
        .write()
        .map(|write| format!("; write it as `{write}`"))
        .unwrap_or_default();
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` names no property, so what it carries would be left unread: \
             {}{advice}",
            quoted(key),
            defect.described(key)
        ),
    )
    .with_subject(subject.to_owned())
}

/// The refusal of the key `key` on the node `subject`, which holds whitespace inside it and is,
/// without that whitespace, what `without` says. `write` is the spelling to write, where one key
/// is meant. `binding` is what the `@context` term of exactly the key's spelling binds, where
/// one does: the message then names it, and offers no S231 spelling, since the author may have
/// meant the bound property.
pub(super) fn inner_whitespace_refusal(
    key: &str,
    without: &str,
    write: Option<&str>,
    binding: Option<&str>,
    colon_defect: bool,
    subject: &str,
) -> Diagnostic {
    let advice = match (binding, write) {
        (Some(binding), _) => format!(
            "the key is the `@context` term that binds `{}`, which is no modeled property; write \
             the bound property with a prefix or as its full IRI",
            oce_diag::quoted_identifier(binding)
        ),
        (None, Some(key)) => format!("write it as `{key}`"),
        (None, None) if colon_defect => {
            "use a prefix and a single colon, with no whitespace".to_owned()
        }
        (None, None) => "write the modeled key exactly, with no whitespace".to_owned(),
    };
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "property key `{}` holds whitespace inside it, so it is read as no modeled property \
             and what it carries would be left unread; without that whitespace, {without}; \
             {advice}",
            crate::excerpt::quoted_key(key)
        ),
    )
    .with_subject(subject.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_empty_prefix_and_a_doubled_colon_after_a_known_prefix_is_a_colon_defect() {
        use ColonDefect::{DoubledColon, EmptyPrefix};
        let bound = |prefix: &str| prefix == "ex";
        for (key, defect) in [
            (":unit", EmptyPrefix(Some("unit"))),
            (":Unit", EmptyPrefix(Some("unit"))),
            (":hasDisplayUnit", EmptyPrefix(Some("hasDisplayUnit"))),
            ("::unit", EmptyPrefix(Some("unit"))),
            (":::MIN", EmptyPrefix(Some("min"))),
            (":note", EmptyPrefix(None)),
            (":x", EmptyPrefix(None)),
            (":", EmptyPrefix(None)),
            (":unit:", EmptyPrefix(None)),
            (": unit", EmptyPrefix(None)),
            ("S231::unit", DoubledColon("S231".to_owned(), Some("unit"))),
            ("s231::unit", DoubledColon("s231".to_owned(), Some("unit"))),
            ("S231:::Min", DoubledColon("S231".to_owned(), Some("min"))),
            (
                "qudt::hasUnit",
                DoubledColon("qudt".to_owned(), Some("hasUnit")),
            ),
            ("ex::note", DoubledColon("ex".to_owned(), None)),
            ("S231::", DoubledColon("S231".to_owned(), None)),
        ] {
            assert_eq!(colon_defect(key, bound), Some(defect), "{key:?}");
        }
        for key in [
            "unit",
            "S231:unit",
            "ex:note",
            "ex:my label",
            "vendor::note",
            "S231:a::b",
            "http://data.ashrae.org/S231#unit",
            "",
        ] {
            assert_eq!(colon_defect(key, bound), None, "{key:?}");
        }
        // The `@context` is asked once, about the prefix, and only for a doubled colon.
        let asked = std::cell::Cell::new(0);
        let counting = |prefix: &str| {
            asked.set(asked.get() + 1);
            prefix == "ex"
        };
        for key in ["ex:note", ":unit", "S231::unit", "vendor::x", "ex::x"] {
            let _ = colon_defect(key, counting);
        }
        assert_eq!(asked.get(), 2);
    }

    #[test]
    fn a_colon_refusal_offers_a_spelling_only_for_a_modeled_name() {
        let refusal = |key: &str| {
            let defect = colon_defect(key, |_| false).expect("a colon defect");
            colon_refusal(key, &defect, "urn:n").message
        };
        assert_eq!(
            refusal(":note"),
            "property key `:note` names no property, so what it carries would be left unread: it \
             has an empty prefix, which names no vocabulary"
        );
        assert_eq!(
            refusal("::unit"),
            "property key `::unit` names no property, so what it carries would be left unread: it \
             has an empty prefix, which names no vocabulary; without its leading colons it is the \
             modeled term `unit`; write it as `S231:unit`"
        );
        assert_eq!(
            refusal("qudt::hasUnit"),
            "property key `qudt::hasUnit` names no property, so what it carries would be left \
             unread: it has a doubled colon after the prefix `qudt`, so what follows names no \
             term; without the extra colon it is the modeled term `hasUnit`; write it as \
             `S231:hasUnit`"
        );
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
        let refused = inner_whitespace_refusal(&long, "it is long", None, None, false, "urn:n");
        assert_eq!(refused.code, DiagCode::MalformedDocument);
        assert_eq!(refused.subject.as_deref(), Some("urn:n"));
        assert!(refused.message.contains(&format!("`{}…`", &long[..61])));
        assert!(!refused.message.contains(&long[..80]));
        let defect = colon_defect(":unit\u{200b}", |_| false).expect("an empty prefix");
        let refused = colon_refusal(":unit\u{200b}", &defect, "urn:n");
        assert!(
            refused.message.contains("`:unit\\u{200B}`"),
            "{}",
            refused.message
        );
    }
}
