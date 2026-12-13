//! How a message quotes document text: bounded (GitHub issue #602) and with every character no
//! reader can see written as an escape (GitHub #641; owner ruling of 2026-11-12).
//!
//! Each diagnostic producer bounds authored identifiers ([`identifier_excerpt`]) and free text
//! ([`reader_text_excerpt`]) before rendering it. [`visible`] escapes each CXF invisible
//! character as `\u{…}`. Both limits include the truncation marker.
//!
//! [`is_cxf_invisible`] includes default ignorables and non-ASCII separators in addition to
//! the two general categories recognized by [`is_format_or_control`]:
//!
//! - **`Cc`** is decided by [`char::is_control`], which the standard library defines as exactly
//!   that category: U+0000 to U+001F and U+007F to U+009F, 65 code points.
//! - **`Cf`** has no standard-library predicate, so [`FORMAT_RANGES`] lists it: the 170 code points
//!   in 21 ranges that Unicode 17.0.0 assigns to the category (`DerivedGeneralCategory.txt`, as
//!   Python's `unicodedata` 17.0.0 reports it), among them U+00AD SOFT HYPHEN, U+180E MONGOLIAN
//!   VOWEL SEPARATOR, U+200B ZERO WIDTH SPACE, U+2060 WORD JOINER and U+FEFF ZERO WIDTH NO-BREAK
//!   SPACE (the byte-order mark). A later Unicode version that adds a `Cf` code point needs the
//!   table extended. `oce-cxf` checks every Unicode scalar value against a verbatim excerpt of
//!   `DerivedGeneralCategory.txt` 17.0.0 checked in beside its tests
//!   (`crates/oce-cxf/tests/fixtures/unicode/`), so a range that drops, gains or shifts a code
//!   point fails there.
//!
//! These live here, beside [`crate::DiagnosticList`], because the closing error of every list
//! quotes a subject this way, whichever stage built the list (issue #726).

use std::borrow::Cow;

/// Maximum bytes of authored free text before escaping, including any truncation marker.
pub const EXCERPT_BYTES: usize = 64;

/// Maximum bytes of a source subject or identifier before escaping, including any truncation marker.
pub const IDENTIFIER_BYTES: usize = 512;

/// A free-text field before escaping. On truncation the marker fits inside [`EXCERPT_BYTES`].
#[must_use]
pub fn reader_text_excerpt(text: &str) -> Cow<'_, str> {
    bounded_excerpt(text, EXCERPT_BYTES)
}

/// An identifier before escaping. On truncation the marker fits inside [`IDENTIFIER_BYTES`].
#[must_use]
pub fn identifier_excerpt(text: &str) -> Cow<'_, str> {
    bounded_excerpt(text, IDENTIFIER_BYTES)
}

/// Render an identifier for display, escaping CXF invisible characters after cutting
/// on a UTF-8 boundary. The pre-escape text, including `…` when cut, fits [`IDENTIFIER_BYTES`]. Never
/// use the returned text as a lookup key.
#[must_use]
pub fn quoted_identifier(text: &str) -> String {
    let field = identifier_excerpt(text);
    match visible(&field) {
        Cow::Owned(escaped) => escaped,
        Cow::Borrowed(_) => field.into_owned(),
    }
}

fn bounded_excerpt(text: &str, limit: usize) -> Cow<'_, str> {
    if text.len() <= limit {
        return Cow::Borrowed(text);
    }
    let mut end = limit - '…'.len_utf8();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut shown = String::with_capacity(end + '…'.len_utf8());
    shown.push_str(&text[..end]);
    shown.push('…');
    Cow::Owned(shown)
}

/// The Unicode 17.0.0 general category `Cf`, as inclusive code-point ranges in ascending order.
///
/// Hidden from the documentation: it is public only so `oce-cxf`'s test can check it, range for
/// range, against the Unicode data excerpt checked in beside that test. Callers decide with
/// [`is_format_or_control`].
#[doc(hidden)]
pub const FORMAT_RANGES: [(u32, u32); 21] = [
    (0x00AD, 0x00AD),
    (0x0600, 0x0605),
    (0x061C, 0x061C),
    (0x06DD, 0x06DD),
    (0x070F, 0x070F),
    (0x0890, 0x0891),
    (0x08E2, 0x08E2),
    (0x180E, 0x180E),
    (0x200B, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x2064),
    (0x2066, 0x206F),
    (0xFEFF, 0xFEFF),
    (0xFFF9, 0xFFFB),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x13430, 0x1343F),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0001, 0xE0001),
    (0xE0020, 0xE007F),
];

/// Whether `c` is in the general category `Cf` ([`FORMAT_RANGES`], by binary search). Never
/// panics and allocates nothing.
///
/// Hidden from the documentation for the reason [`FORMAT_RANGES`] is: callers decide with
/// [`is_format_or_control`].
#[doc(hidden)]
#[must_use]
pub fn is_format(c: char) -> bool {
    let code = u32::from(c);
    FORMAT_RANGES
        .binary_search_by(|&(low, high)| {
            if high < code {
                std::cmp::Ordering::Less
            } else if low > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Whether `c` is a Unicode format (`Cf`) or control (`Cc`) character.
///
/// `Cc` is [`char::is_control`]: U+0000 to U+001F and U+007F to U+009F, the tab, the line feed,
/// the carriage return and U+0085 among them. `Cf` is the 170 code points Unicode 17.0.0 assigns
/// to the category, among them U+00AD SOFT HYPHEN, U+180E MONGOLIAN VOWEL SEPARATOR, U+200B ZERO
/// WIDTH SPACE, the bidirectional controls U+202A to U+202E and U+2066 to U+2069, U+2060 WORD
/// JOINER and U+FEFF, the byte-order mark. Nothing else is: not a space or a no-break space, not a
/// line or paragraph separator (U+2028, U+2029: category `Z`), not a variation selector or a
/// combining mark (`M`), not a private-use, surrogate or unassigned code point (`Co`, `Cs`, `Cn`).
///
/// For CXF input and diagnostic escaping use the broader [`is_cxf_invisible`].
#[must_use]
pub fn is_format_or_control(c: char) -> bool {
    c.is_control() || is_format(c)
}

/// Whether CXF refuses `c` in property keys, terms and typing tokens. Unicode 17.0.0:
/// `Cc`, `Cf`, `Default_Ignorable_Code_Point` and all separators except ASCII space.
/// This includes invisible fillers and variation selectors that are neither controls nor
/// format characters. No normalization or private-use restriction. Allocation-free and total.
#[must_use]
pub fn is_cxf_invisible(c: char) -> bool {
    // Generated inclusive union; source excerpts and exhaustive oracle in oce-cxf
    // (tests/fixtures/unicode/README.md). Coalesce overlaps and adjacent points.
    const RANGES: &[(u32, u32)] = &[
        (0x0000, 0x001F),
        (0x007F, 0x00A0),
        (0x00AD, 0x00AD),
        (0x034F, 0x034F),
        (0x0600, 0x0605),
        (0x061C, 0x061C),
        (0x06DD, 0x06DD),
        (0x070F, 0x070F),
        (0x0890, 0x0891),
        (0x08E2, 0x08E2),
        (0x115F, 0x1160),
        (0x1680, 0x1680),
        (0x17B4, 0x17B5),
        (0x180B, 0x180F),
        (0x2000, 0x200F),
        (0x2028, 0x202F),
        (0x205F, 0x206F),
        (0x3000, 0x3000),
        (0x3164, 0x3164),
        (0xFE00, 0xFE0F),
        (0xFEFF, 0xFEFF),
        (0xFFA0, 0xFFA0),
        (0xFFF0, 0xFFFB),
        (0x110BD, 0x110BD),
        (0x110CD, 0x110CD),
        (0x13430, 0x1343F),
        (0x1BCA0, 0x1BCA3),
        (0x1D173, 0x1D17A),
        (0xE0000, 0xE0FFF),
    ];
    if c.is_ascii() {
        return c.is_ascii_control();
    }
    let code = u32::from(c);
    RANGES
        .get(RANGES.partition_point(|&(_, end)| end < code))
        .is_some_and(|&(start, _)| start <= code)
}

/// `text` with each CXF invisible character ([`is_cxf_invisible`]) written as `\u{…}`
/// (at least four upper-case hex digits), so a message never carries one as it is. Never panics;
/// it allocates only when it escapes.
#[must_use]
pub fn visible(text: &str) -> Cow<'_, str> {
    use std::fmt::Write;
    let mut hidden = text.match_indices(is_cxf_invisible).peekable();
    if hidden.peek().is_none() {
        return Cow::Borrowed(text);
    }
    let mut shown = String::with_capacity(text.len());
    let mut start = 0;
    for (offset, matched) in hidden {
        shown.push_str(&text[start..offset]);
        for c in matched.chars() {
            write!(shown, "\\u{{{:04X}}}", u32::from(c))
                .expect("writing to a String is infallible");
        }
        start = offset + matched.len();
    }
    shown.push_str(&text[start..]);
    Cow::Owned(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_fields_keep_fitting_text_and_include_the_marker_in_the_limit() {
        for (limit, render) in [
            (
                EXCERPT_BYTES,
                reader_text_excerpt as fn(&str) -> Cow<'_, str>,
            ),
            (IDENTIFIER_BYTES, identifier_excerpt),
        ] {
            for size in [limit - 1, limit] {
                let fitting = "x".repeat(size);
                assert_eq!(render(&fitting), fitting);
            }
            assert_eq!(
                render(&"x".repeat(limit + 1)),
                format!("{}…", "x".repeat(limit - 3))
            );
            let prefix = "x".repeat(limit - 4);
            assert_eq!(render(&format!("{prefix}界yz")), format!("{prefix}…"));
            let prefix = "x".repeat(limit - 6);
            assert_eq!(render(&format!("{prefix}界wxyz")), format!("{prefix}界…"));
        }
    }

    #[test]
    fn the_format_table_is_unicode_17_s_cf_in_ascending_disjoint_ranges() {
        let size: u32 = FORMAT_RANGES.iter().map(|(low, high)| high - low + 1).sum();
        assert_eq!(size, 170, "Unicode 17.0.0 assigns 170 code points to Cf");
        for pair in FORMAT_RANGES.windows(2) {
            assert!(
                pair[0].1 + 1 < pair[1].0,
                "ranges ascend and never touch: {pair:?}"
            );
        }
        for (low, high) in FORMAT_RANGES {
            assert!(low <= high);
            for edge in [low, high] {
                assert!(
                    is_format(char::from_u32(edge).expect("a scalar value")),
                    "{edge:04X}"
                );
            }
            // The code points just outside each range are not Cf (U+2065, between two ranges, is
            // unassigned).
            for outside in [low - 1, high + 1] {
                if let Some(c) = char::from_u32(outside) {
                    assert!(!is_format(c), "{outside:04X}");
                }
            }
        }
    }

    #[test]
    fn printable_ascii_is_visible_and_non_ascii_separators_are_escaped() {
        for c in '\0'..='\u{7f}' {
            assert_eq!(is_cxf_invisible(c), !(' '..='~').contains(&c));
        }
        assert_eq!(
            visible("a b\u{A0}\u{1680}\u{2028}\u{2029}\u{3000}\u{034F}\u{E0100}"),
            "a b\\u{00A0}\\u{1680}\\u{2028}\\u{2029}\\u{3000}\\u{034F}\\u{E0100}"
        );
    }

    #[test]
    fn a_message_writes_each_invisible_character_as_an_escape() {
        assert_eq!(visible("S231:Block"), "S231:Block");
        assert!(matches!(visible("S231:Block"), Cow::Borrowed(_)));
        assert_eq!(
            visible("\u{200B}S231:\u{1}Block"),
            "\\u{200B}S231:\\u{0001}Block"
        );
        assert_eq!(visible("\u{E0001}"), "\\u{E0001}");
    }
}
