//! Lexical checks for unread graph properties only. Never repair an identity or typing token.

use super::{
    Expansion, Iri, KeyExpansion, KeyMeaning, NamespaceMiss, PrefixTable, UnreadHasUnit,
    bare_modeled_name, expand_key, expand_token,
};
use crate::export::S231_CONTEXT_IRI;
use crate::unit_iri::QUDT_SCHEMA_NAMESPACES;

/// A binding can contribute part or all of a local name to many keys. Scan its bytes once,
/// retaining only offending scalars and long local names, in prefix table order.
pub(super) struct LocalNames<'a> {
    non_ascii: Vec<(&'a str, char)>,
    long: Vec<(&'a str, Edges<'a>)>,
}

const EDGE: [char; 4] = ['.', '_', ';', ':'];
// Only a cache threshold. Both paths compare the complete spelling.
const CACHE_AFTER: usize = 64;

#[derive(Clone, Copy)]
struct Edges<'a> {
    core: &'a str,
    trailing: bool,
}

impl<'a> Edges<'a> {
    fn of(text: &'a str) -> Self {
        Self {
            core: text.trim_matches(EDGE),
            trailing: text.ends_with(EDGE),
        }
    }

    /// Punctuation at the split is internal if both pieces contribute letters.
    fn name(self, suffix: &str) -> Option<&'static str> {
        let right = suffix.trim_matches(EDGE);
        if self.core.is_empty() {
            return bare_modeled_name(right);
        }
        if right.is_empty() {
            return bare_modeled_name(self.core);
        }
        if self.trailing || suffix.starts_with(EDGE) {
            return None;
        }
        // Compare a split ASCII name without allocating a joined spelling.
        super::unread_modeled_key::s231_names().find(|name| {
            name.split_at_checked(self.core.len())
                .is_some_and(|(a, b)| {
                    a.eq_ignore_ascii_case(self.core) && b.eq_ignore_ascii_case(right)
                })
        })
    }
}

impl<'a> LocalNames<'a> {
    pub(super) fn new(table: &'a PrefixTable) -> Self {
        let mut result = Self {
            non_ascii: Vec::new(),
            long: Vec::new(),
        };
        for (term, iri) in table {
            let Some(local) = schema(Iri::whole(iri)) else {
                continue;
            };
            let (head, _) = local.pieces();
            if let Some(c) = head.chars().find(|c| !c.is_ascii()) {
                result.non_ascii.push((term, c));
            }
            if head.len() > CACHE_AFTER {
                result.long.push((term, Edges::of(head)));
            }
        }
        result
    }

    /// A namespace is ASCII, so the first non-ASCII scalar in its expansion is in the
    /// local name. Only the authored suffix needs scanning on each use of a prefix.
    pub(super) fn non_ascii(&self, key: &str, table: &PrefixTable) -> Option<char> {
        if self.non_ascii.is_empty() && key.is_ascii() {
            return None;
        }
        // `@` keywords bypass the ordinary whitespace pass; check a wrapped compact
        // spelling here too. A whole-token binding still wins over splitting.
        let inner = unwrapped(key);
        let compact = inner
            .filter(|s| !table.contains_key(*s))
            .and_then(super::without_whitespace);
        let key = compact.as_deref().or(inner).unwrap_or(key);
        let first = |s: &str| s.chars().find(|c| !c.is_ascii());
        let bound = |name: &str| {
            self.non_ascii
                .binary_search_by_key(&name, |&(k, _)| k)
                .ok()
                .map(|i| self.non_ascii[i].1)
        };
        match expand_token(key, table) {
            Expansion::Expanded(iri) => {
                schema(iri)?;
                if table.contains_key(key) {
                    return bound(key);
                }
                let (prefix, suffix) = key.split_once(':')?;
                bound(prefix).or_else(|| first(suffix))
            }
            Expansion::Relative | Expansion::Verbatim => {
                if let Some((prefix, local)) = key.split_once(':')
                    && (prefix.eq_ignore_ascii_case("S231") || prefix.eq_ignore_ascii_case("qudt"))
                {
                    // A declared foreign prefix wins over the lexical resemblance. With
                    // whitespace in the suffix the compact candidate is checked separately.
                    return if table.contains_key(prefix) {
                        None
                    } else {
                        first(local)
                    };
                }
                schema(Iri::whole(key))?;
                first(key)
            }
        }
    }

    /// Only called for unread keys: an exact modeled local name has already been read
    /// or refused for case. Inspect both edges without rescanning a long shared prefix.
    pub(super) fn spelling_miss(
        &self,
        key: &str,
        iri: Iri<'_>,
        written: bool,
        table: &PrefixTable,
    ) -> KeyMeaning {
        let s231 = iri
            .strip_prefix(S231_CONTEXT_IRI)
            .or_else(|| iri.strip_prefix("S231:"));
        let local = schema(iri);
        let Some(local) = local else {
            return authority_miss(iri);
        };
        let (head, suffix) = local.pieces();
        let edges = if !written && head.len() > CACHE_AFTER {
            let term = if table.contains_key(key) {
                key
            } else {
                key.split_once(':').map_or(key, |(prefix, _)| prefix)
            };
            self.long
                .binary_search_by_key(&term, |&(k, _)| k)
                .ok()
                .map(|i| self.long[i].1)
        } else {
            None
        };
        let edges = edges.unwrap_or_else(|| Edges::of(head));
        if edges.core.len() == head.len() && !suffix.starts_with(EDGE) && !suffix.ends_with(EDGE) {
            return KeyMeaning::Unrelated;
        }
        edges
            .name(suffix)
            .filter(|name| s231.is_some() || *name == "hasUnit")
            .map_or(KeyMeaning::Unrelated, KeyMeaning::Punctuation)
    }
}

fn schema(iri: Iri<'_>) -> Option<Iri<'_>> {
    iri.strip_prefix(S231_CONTEXT_IRI)
        .or_else(|| iri.strip_prefix("S231:"))
        .or_else(|| iri.strip_prefix("qudt:"))
        .or_else(|| {
            QUDT_SCHEMA_NAMESPACES
                .iter()
                .find_map(|ns| iri.strip_prefix(ns))
        })
}

/// The web authority examples have short fixed hosts, paths and modeled local names.
fn authority_miss(iri: Iri<'_>) -> KeyMeaning {
    const LIMIT: usize = 96;
    if iri.len() > LIMIT {
        return KeyMeaning::Unrelated;
    }
    let (bytes, len) = iri.lead::<LIMIT>();
    let Ok(key) = std::str::from_utf8(&bytes[..len]) else {
        return KeyMeaning::Unrelated;
    };
    authority(key).unwrap_or(KeyMeaning::Unrelated)
}

fn unwrapped(key: &str) -> Option<&str> {
    key.strip_prefix('@')
        .filter(|inner| inner.contains(':'))
        .or_else(|| key.strip_prefix("_:"))
        .or_else(|| key.strip_prefix('<')?.strip_suffix('>'))
}

/// A keyword, blank-node marker or angle brackets around a property. Reuse the ordinary
/// expansion for a wrapped alias, but never reinterpret a JSON-LD keyword as a field.
pub(super) fn wrapped(key: &str, table: &PrefixTable) -> Option<&'static str> {
    if key == "@value" {
        return None;
    }
    let inner = unwrapped(key).or_else(|| key.strip_prefix('@'))?;
    if let Some(name) = bare_modeled_name(inner) {
        return Some(name);
    }
    if key.starts_with('@') && !inner.contains(':') {
        return None;
    }
    match expand_key(inner, table) {
        KeyExpansion::Own(name) => Some(name),
        _ => None,
    }
}

/// Malformed web authorities, including scheme-relative and schemeless spellings. Compare
/// the entire host and path; never match a suffix of another host, port or versioned path.
fn authority(key: &str) -> Option<KeyMeaning> {
    let rest = match key.split_once(':') {
        Some((scheme, rest))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            rest
        }
        Some(_) => return None,
        None => key,
    };
    let host_path = rest.trim_start_matches(['/', '\\']);
    let (host, path) = host_path.split_once(['/', '\\'])?;
    let (local, qudt) = if host.eq_ignore_ascii_case("data.ashrae.org") {
        (path.strip_prefix("S231#")?, false)
    } else if host.eq_ignore_ascii_case("qudt.org") {
        let path = path.strip_prefix("schema")?.strip_prefix(['/', '\\'])?;
        (
            path.strip_prefix("qudt")?.strip_prefix(['#', '/', '\\'])?,
            true,
        )
    } else {
        return None;
    };
    // Ordinary web IRIs belong to the existing namespace and case rules.
    if rest.starts_with("//")
        && rest.len() - host_path.len() == 2
        && rest != key
        && !rest.contains('\\')
    {
        return None;
    }
    let name = bare_modeled_name(local)?;
    let written = key[..key.len() - local.len()].to_owned();
    if qudt {
        return (name == "hasUnit")
            .then_some(KeyMeaning::Unread(UnreadHasUnit::Namespace(written)));
    }
    Some(KeyMeaning::Namespace(NamespaceMiss {
        name,
        cased: local != name,
        written,
    }))
}
