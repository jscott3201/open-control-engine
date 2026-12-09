//! Bounded quotations of document text in diagnostic messages (GitHub issue #602).
//!
//! Keys and free text fit [`oce_diag::EXCERPT_BYTES`] before escaping. Subjects and identifiers
//! use [`oce_diag::quoted_identifier`] instead. Both limits include the truncation marker;
//! neither quotation changes the identity used for lookup.

use oce_diag::{reader_text_excerpt as excerpt, visible};

use crate::json_members::JsonMembers;

/// The most keys one message names; the rest are counted.
const NAMED_KEYS: usize = 4;

/// Render an authored field for a reader diagnostic, cutting before escaping so both the work
/// and the amount of source text shown are bounded. Never use this spelling for lookup.
pub(crate) fn quoted(text: &str) -> String {
    visible(&excerpt(text)).into_owned()
}

/// The keys of `keys`, in key order and each an [`excerpt`]: `` the key `k` `` for one,
/// `` the keys `a`, `b` `` for several, at most four of them, then how many more.
pub(crate) fn named_keys(keys: &JsonMembers) -> String {
    let named: Vec<String> = keys
        .keys()
        .take(NAMED_KEYS)
        .map(|key| format!("`{}`", quoted(key)))
        .collect();
    let noun = if keys.len() == 1 {
        "the key"
    } else {
        "the keys"
    };
    let list = named.join(", ");
    match keys.len() - named.len() {
        0 => format!("{noun} {list}"),
        more => format!("{noun} {list} and {more} more"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repeated_members::Place;
    use oce_diag::EXCERPT_BYTES;

    #[test]
    fn keys_are_named_up_to_four_each_as_an_excerpt() {
        let keys = |names: &[&str]| -> JsonMembers {
            let members = names
                .iter()
                .map(|name| (Box::<str>::from(*name), crate::JsonText::null()))
                .collect();
            JsonMembers::from_written::<serde_json::Error>(members, Place::Nested)
                .expect("no key twice")
        };
        assert_eq!(named_keys(&keys(&["a"])), "the key `a`");
        assert_eq!(named_keys(&keys(&["b", "a"])), "the keys `a`, `b`");
        assert_eq!(
            named_keys(&keys(&["a", "b", "c", "d", "e"])),
            "the keys `a`, `b`, `c`, `d` and 1 more"
        );
        let lead = format!("\u{202e}{}", "x".repeat(EXCERPT_BYTES - 7));
        let long = format!("{lead}界{}", "x".repeat((1 << 20) - 63));
        assert_eq!(
            named_keys(&keys(&[&long])),
            format!("the key `\\u{{202E}}{}…`", "x".repeat(EXCERPT_BYTES - 7))
        );
    }
}
