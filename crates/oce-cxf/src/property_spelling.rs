//! Lexical checks for unread graph properties only. Never repair an identity or typing token.

use super::{
    Expansion, Iri, KeyExpansion, KeyMeaning, NamespaceMiss, PrefixTable, UnreadHasUnit,
    bare_modeled_name, expand_key, expand_token,
};
use crate::export::S231_CONTEXT_IRI;
use crate::unit_iri::QUDT_SCHEMA_NAMESPACES;

/// A binding can contribute part or all of a local name to many keys. Scan its bytes once,
/// retaining only offending bindings, in the prefix table's sorted order.
pub(super) struct LocalNames<'a>(Vec<(&'a str, char)>);

impl<'a> LocalNames<'a> {
    pub(super) fn new(table: &'a PrefixTable) -> Self {
        Self(
            table
                .iter()
                .filter_map(|(term, iri)| {
                    schema(Iri::whole(iri))?;
                    Some((term.as_str(), iri.chars().find(|c| !c.is_ascii())?))
                })
                .collect(),
        )
    }

    /// A namespace is ASCII, so the first non-ASCII scalar in its expansion is in the
    /// local name. Only the authored suffix needs scanning on each use of a prefix.
    pub(super) fn non_ascii(&self, key: &str, table: &PrefixTable) -> Option<char> {
        if self.0.is_empty() && key.is_ascii() {
            return None;
        }
        let first = |s: &str| s.chars().find(|c| !c.is_ascii());
        let bound = |name: &str| {
            self.0
                .binary_search_by_key(&name, |&(k, _)| k)
                .ok()
                .map(|i| self.0[i].1)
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
            _ => {
                if let Some(local) = key
                    .strip_prefix("qudt:")
                    .or_else(|| key.strip_prefix("S231:"))
                {
                    return first(local);
                }
                schema(Iri::whole(key))?;
                first(key)
            }
        }
    }
}

fn schema(iri: Iri<'_>) -> Option<Iri<'_>> {
    iri.strip_prefix(S231_CONTEXT_IRI).or_else(|| {
        QUDT_SCHEMA_NAMESPACES
            .iter()
            .find_map(|ns| iri.strip_prefix(ns))
    })
}

/// A bounded view suffices for an ASCII namespace, a modeled name and its punctuation.
/// In particular, never join a long repeated binding to test an extension key.
pub(super) fn spelling_miss(iri: Iri<'_>) -> KeyMeaning {
    const LIMIT: usize = 96;
    if iri.len() > LIMIT {
        return KeyMeaning::Unrelated;
    }
    let (bytes, len) = iri.lead::<LIMIT>();
    let Ok(key) = std::str::from_utf8(&bytes[..len]) else {
        return KeyMeaning::Unrelated;
    };
    authority(key)
        .or_else(|| punctuation(key).map(KeyMeaning::Punctuation))
        .unwrap_or(KeyMeaning::Unrelated)
}

/// Check only leading/trailing punctuation on a modeled name. Internal punctuation,
/// longer names and other vocabularies belong to their authors.
fn punctuation(key: &str) -> Option<&'static str> {
    let local = key
        .strip_prefix("S231:")
        .or_else(|| key.strip_prefix(S231_CONTEXT_IRI));
    let qudt = || {
        key.strip_prefix("qudt:").or_else(|| {
            QUDT_SCHEMA_NAMESPACES
                .iter()
                .find_map(|ns| key.strip_prefix(ns))
        })
    };
    let text = local.or_else(qudt)?;
    let trimmed = text.trim_matches(['.', '_', ';', ':']);
    if text == trimmed {
        return None;
    }
    let name = bare_modeled_name(trimmed)?;
    (local.is_some() || name == "hasUnit").then_some(name)
}

/// A keyword, blank-node marker or angle brackets around a property. Reuse the ordinary
/// expansion for a wrapped alias, but never reinterpret a JSON-LD keyword as a field.
pub(super) fn wrapped(key: &str, table: &PrefixTable) -> Option<&'static str> {
    if key == "@value" {
        return None;
    }
    let inner = key
        .strip_prefix('@')
        .or_else(|| key.strip_prefix("_:"))
        .or_else(|| key.strip_prefix('<')?.strip_suffix('>'))?;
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
        (path.strip_prefix("qudt")?.strip_prefix(['#', '/'])?, true)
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
