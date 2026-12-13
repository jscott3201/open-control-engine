//! CXF property keys, typing tokens and terms share the Unicode 17.0.0 policy in
//! [`oce_diag::is_cxf_invisible`]. See `tests/fixtures/unicode` for the source excerpts.

/// First refused scalar, scanning the document-bounded slice once without allocating.
pub(crate) fn first_invisible(text: &str) -> Option<char> {
    text.chars().find(|&c| oce_diag::is_cxf_invisible(c))
}

/// How a message names `c`: its code point and category, `U+200B, a format character (Cf)`.
pub(crate) fn describe(c: char) -> String {
    let kind = if c.is_control() {
        "a control character (Cc)"
    } else if oce_diag::is_format(c) {
        "a format character (Cf)"
    } else if c.is_whitespace() {
        "a non-ASCII separator"
    } else {
        "a default-ignorable character"
    };
    format!("U+{:04X}, {kind}", u32::from(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oce_diag::{FORMAT_RANGES, is_format, is_format_or_control};

    /// The `Cc` and `Cf` sections of Unicode 17.0.0's `DerivedGeneralCategory.txt`, verbatim, with
    /// its header (`tests/fixtures/unicode/README.md` says how they were cut and checked).
    const DERIVED_CC_CF: &str =
        include_str!("../tests/fixtures/unicode/DerivedGeneralCategory-17.0.0-Cc-Cf.txt");

    /// The excerpt's data lines as `(first, last, category)`, each section's stated total checked
    /// against the code points its lines list.
    fn derived_ranges() -> Vec<(u32, u32, &'static str)> {
        assert_eq!(
            DERIVED_CC_CF.lines().next(),
            Some("# DerivedGeneralCategory-17.0.0.txt"),
            "the excerpt is of Unicode 17.0.0"
        );
        let mut ranges = Vec::new();
        let mut section = 0;
        let mut totals = Vec::new();
        for line in DERIVED_CC_CF.lines() {
            if let Some(total) = line.strip_prefix("# Total code points: ") {
                totals.push((total.parse::<u32>().expect("a count"), section));
                section = 0;
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (field, _comment) = line.split_once('#').expect("a data line has a comment");
            let (points, category) = field.split_once(';').expect("a data line has a category");
            let parse = |hex: &str| u32::from_str_radix(hex.trim(), 16).expect("hex code point");
            let (first, last) = match points.split_once("..") {
                Some((first, last)) => (parse(first), parse(last)),
                None => (parse(points), parse(points)),
            };
            assert!(first <= last, "{line}");
            section += last - first + 1;
            ranges.push((first, last, category.trim()));
        }
        assert_eq!(
            totals,
            [(65, 65), (170, 170)],
            "each section's stated total"
        );
        ranges
    }

    #[test]
    fn invisible_policy_matches_the_unicode_union_on_every_scalar() {
        assert_eq!(char::UNICODE_VERSION, (17, 0, 0));
        let mut points = std::collections::BTreeSet::new();
        for source in [
            DERIVED_CC_CF,
            include_str!("../tests/fixtures/unicode/DerivedGeneralCategory-17.0.0-Z.txt"),
            include_str!(
                "../tests/fixtures/unicode/DerivedCoreProperties-17.0.0-Default-Ignorable.txt"
            ),
        ] {
            for line in source
                .lines()
                .filter(|line| !line.starts_with('#') && !line.is_empty())
            {
                let field = line.split_once(';').unwrap().0.trim();
                let (first, last) = field.split_once("..").unwrap_or((field, field));
                let hex = |s| u32::from_str_radix(s, 16).unwrap();
                points.extend(hex(first)..=hex(last));
            }
        }
        assert!(points.remove(&32));
        assert_eq!(points.len(), 4289);
        let mut expected = points.into_iter().peekable();
        for c in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            assert_eq!(
                oce_diag::is_cxf_invisible(c),
                expected.next_if_eq(&u32::from(c)).is_some(),
                "{c:?}"
            );
        }
        assert_eq!(expected.next(), None);
    }

    #[test]
    fn the_format_table_holds_every_code_point_unicode_17_assigns_to_cf_and_no_other() {
        // The second review of GitHub #641 shifted `(0x0890, 0x0891)` to `(0x0891, 0x0892)` and
        // every shape test above still passed. This one reads the categories from Unicode's own
        // data and checks every scalar value, so a range that drops, gains or shifts a code point
        // fails (that shift fails it at `U+0890 as Cf`).
        let derived = derived_ranges();
        let category = |code: u32| {
            derived
                .iter()
                .find(|&&(first, last, _)| (first..=last).contains(&code))
                .map(|&(_, _, category)| category)
        };
        let mut counts = (0, 0);
        for code in 0..=u32::from(char::MAX) {
            let Some(c) = char::from_u32(code) else {
                continue; // A surrogate is no scalar value, and its category is `Cs`.
            };
            let expected = category(code);
            assert_eq!(is_format(c), expected == Some("Cf"), "U+{code:04X} as Cf");
            assert_eq!(c.is_control(), expected == Some("Cc"), "U+{code:04X} as Cc");
            assert_eq!(
                is_format_or_control(c),
                expected.is_some(),
                "U+{code:04X} as either"
            );
            match expected {
                Some("Cf") => counts.0 += 1,
                Some("Cc") => counts.1 += 1,
                Some(other) => panic!("U+{code:04X}: an unexpected category `{other}`"),
                None => {}
            }
        }
        assert_eq!(counts, (170, 65), "the code points checked as Cf and Cc");
        // The table's ranges are the excerpt's `Cf` lines, one for one.
        let listed: Vec<(u32, u32)> = derived
            .iter()
            .filter(|&&(_, _, category)| category == "Cf")
            .map(|&(first, last, _)| (first, last))
            .collect();
        assert_eq!(listed, FORMAT_RANGES, "the table is the excerpt's Cf lines");
    }

    #[test]
    fn the_reviewed_invisible_characters_are_format_or_control_and_visible_letters_are_not() {
        for c in [
            '\u{200B}',
            '\u{FEFF}',
            '\u{2060}',
            '\u{180E}',
            '\u{AD}',
            '\u{200D}',
            '\u{202E}',
            '\u{E0001}',
            '\u{1D173}',
            '\u{061C}',
        ] {
            assert!(
                is_format(c) && is_format_or_control(c),
                "{:04X}",
                u32::from(c)
            );
        }
        for c in [
            '\u{0}', '\u{1}', '\t', '\n', '\r', '\u{7F}', '\u{85}', '\u{9F}',
        ] {
            assert!(
                c.is_control() && is_format_or_control(c),
                "{:04X}",
                u32::from(c)
            );
            assert!(!is_format(c));
        }
        for c in [
            'a', ' ', '\u{A0}', '\u{200A}', '\u{3000}', '\u{2028}', 'é', '😀', '\u{A0}',
        ] {
            assert!(!is_format_or_control(c), "{:04X}", u32::from(c));
        }
        assert_eq!(first_invisible("S\u{200B}231:Block"), Some('\u{200B}'));
        assert_eq!(first_invisible("S231:Block"), None);
    }

    #[test]
    fn a_message_names_an_invisible_character_by_code_point_and_category() {
        assert_eq!(describe('\u{FEFF}'), "U+FEFF, a format character (Cf)");
        assert_eq!(describe('\u{1}'), "U+0001, a control character (Cc)");
    }
}
