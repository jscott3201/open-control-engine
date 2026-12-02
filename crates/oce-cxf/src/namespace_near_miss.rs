//! Near misses of a vocabulary namespace: an IRI that is not in the namespace as written, and
//! would be under a spelling of it a document writes by mistake (issue #675; owner ruling of
//! 2026-11-20).
//!
//! The readers match a vocabulary by string: a key, a term or a typing token is in a namespace
//! when it starts with the namespace IRI, byte for byte. So an IRI one edit from the namespace is
//! in "another vocabulary" to every check, and whatever it carries is left unread without a word.
//! [`namespace_near_miss`] is the one decision of which spellings are that near: given an IRI and
//! a namespace, it says whether the IRI is a near miss of the namespace and, if so, where the
//! namespace as written ends and the local name begins. The caller holds the local name to its own
//! closed list and refuses with its own code; this module refuses nothing and knows no
//! vocabulary.
//!
//! An IRI is a near miss of `scheme://host/path` followed by one separator (`#` or `/`) when it
//! differs from the namespace only in these ways, alone or together:
//!
//! - **the scheme's letter case** (`HTTP://`; a scheme is case-insensitive, RFC 3986 §3.1);
//! - **`http` for `https` or the reverse**: another IRI, one character away;
//! - **the host's letter case** (`http://QUDT.org/`; RFC 3986 §3.2.2);
//! - **a default port**: an empty one, `:80` under `http` or `:443` under `https`, which RFC 3986
//!   §3.2.3 reads as no port;
//! - **the separator**: the other one, more than one in any mix, or none (`…/qudt/hasUnit` for a
//!   `#` namespace, `…/qudt/#hasUnit`, `…/qudthasUnit`);
//! - **the path's ASCII letter case** (`…/s231#`; issue #830 for a modeled key, issue #636 for a
//!   typing token). RFC 3986 leaves a path case-sensitive, so this is another IRI, one a document
//!   writes by mistake. The result says whether the path was written in another case
//!   ([`NamespaceNearMiss::path_cased`]): a caller with a rule of its own for an IRI that differs
//!   in letter case alone (a modeled key, issue #691) asks it;
//! - **an empty path segment**: more than one `/` where the namespace's path has one, before any
//!   of its segments (`http://data.ashrae.org//S231#`, `http://qudt.org/schema//qudt#`; owner
//!   ruling of 2026-12-01, issue #830). RFC 3986 keeps an empty segment, so this is another IRI
//!   too. (More than one `/` after the path is a repeated separator, above.)
//!
//! Nothing else is one: past these edits an IRI is read as written, with no RFC 3986
//! normalisation.
//!
//! - **The path up to the separator** is the namespace's, segment for segment and letter for
//!   letter in any ASCII case. Another path is another namespace, a longer one among them:
//!   `…/schema/qudt/2.1/` under a `#` namespace is the namespace with the wrong separator and the
//!   local name `2.1/…`, never a namespace of its own. A letter outside ASCII is compared as
//!   written (`…/ſ231#` is no case of `…/S231#`), and so are dot segments (`…/./S231#`,
//!   `…/x/../S231#`).
//! - **With no separator at all, what follows the path must be one name**: it holds no `#`, `/`
//!   or `?`. Otherwise the path merely begins like the namespace's and is some other namespace
//!   with a separator of its own: `…/schema/qudt-extra#hasUnit` and `…/S231P#unit` are no near
//!   miss of `…/schema/qudt#` and `…/S231#`. So `…/qudthasUnit` is a near miss with the local name
//!   `hasUnit`, and `…/qudtXhasUnit` one with the local name `XhasUnit`, which a caller holding
//!   the local name to a closed list does not match.
//! - **Another port is another authority**, and so is user information: everything between `://`
//!   and the port is compared with the namespace's host, so `user@qudt.org` is not `qudt.org`.
//!   Another host is another authority too, `www.qudt.org` among them.
//! - **A percent-encoded octet** where the namespace has the character, and a trailing dot on the
//!   host, are read as written.
//! - **An IRI that is in the namespace exactly** is not a near miss: the caller reads it.
//!
//! Work is a handful of comparisons over the IRI, linear in its length. Nothing is allocated,
//! nothing is dereferenced, and no input panics.

/// Where a near miss of a namespace splits: the namespace as the IRI writes it, and what follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NamespaceNearMiss<'a> {
    /// The namespace as the IRI writes it: scheme, authority, path and whatever separators follow
    /// (`https://qudt.org/schema/qudt#`, `http://qudt.org:80/schema/qudt/#`,
    /// `http://qudt.org/schema/qudt` where there is none).
    pub(crate) written: &'a str,
    /// The rest of the IRI: the local name it would have in the namespace. It never starts with
    /// `#` or `/`, it is empty when the IRI is a spelling of the namespace alone, and where
    /// `written` ends in no separator it holds no `#`, `/` or `?`.
    pub(crate) local: &'a str,
    /// Whether the path is the namespace's only once ASCII letter case is ignored.
    pub(crate) path_cased: bool,
}

/// How the start of an IRI's path spells a namespace's path.
struct StemSpelling<'a> {
    /// What follows the path.
    after: &'a str,
    /// Whether a segment of the path is written in another ASCII letter case.
    cased: bool,
    /// Whether the path has an empty segment: more than one `/` before one of its segments.
    empty_segment: bool,
}

/// `rest` without the namespace's path `stem` at its start, segment for segment, each `/` of the
/// stem written as one or more and each segment in any ASCII letter case, and how it is spelled;
/// or `None` when `rest` does not start with it. `stem` is empty or a run of `/segment` (no
/// namespace this crate reads has an empty segment of its own). Work is linear in `stem` and in
/// the `/` characters `rest` repeats; nothing is cut off a character boundary.
fn strip_stem<'a>(rest: &'a str, stem: &str) -> Option<StemSpelling<'a>> {
    let mut spelling = StemSpelling {
        after: rest,
        cased: false,
        empty_segment: false,
    };
    for segment in stem.split('/').skip(1) {
        let slashes = spelling.after.strip_prefix('/')?;
        let segment_start = slashes.trim_start_matches('/');
        spelling.empty_segment |= segment_start.len() != slashes.len();
        let written = segment_start.get(..segment.len())?;
        if written != segment {
            if !written.eq_ignore_ascii_case(segment) {
                return None;
            }
            spelling.cased = true;
        }
        // A match is the segment, in other ASCII letters at most, so the cut after it is a
        // boundary too.
        spelling.after = &segment_start[segment.len()..];
    }
    Some(spelling)
}

/// Whether `iri` is a near miss of `namespace`, and where it splits if it is.
///
/// `namespace` is a namespace IRI the caller reads a vocabulary in, a constant of the form
/// `scheme://host/path` followed by one `#` or `/`, with no port (`http://qudt.org/schema/qudt#`,
/// `http://data.ashrae.org/S231#`). `iri` is an absolute IRI, already expanded against its
/// document's `@context`; nothing is expanded or trimmed here.
///
/// Returns `Some` when `iri` is the namespace under one or more of the near-miss spellings the
/// module documentation lists (scheme case, `http` against `https`, host case, a default port, the
/// separator, the path's case, an empty path segment), followed by a local name, the empty one
/// included. Where the IRI has one or more separators after the namespace's path, the local name
/// is everything after them. Where it has none, the local name is everything after the path and
/// must hold no `#`, `/` or `?`: an IRI whose path only begins like the namespace's and goes on to
/// a separator of its own is in another namespace, and is `None`.
///
/// Returns `None` as well when `iri` is in `namespace` exactly as written (the scheme, host and
/// path byte for byte, no port, and the one separator), when it is anywhere else, and when
/// `namespace` has no `://`, carries a port, or does not end in `#` or `/`.
///
/// A vocabulary read in two namespaces that differ only in the separator
/// ([`crate::QUDT_SCHEMA_NAMESPACES`]) has each one a near miss of the other, so such a caller
/// asks whether the IRI is in either exactly before it asks this.
///
/// The two slices returned are `iri` cut in two, so `written` then `local` is `iri`. Work is
/// linear in the length of `iri`; it allocates nothing and never panics.
#[must_use]
pub(crate) fn namespace_near_miss<'a>(
    iri: &'a str,
    namespace: &str,
) -> Option<NamespaceNearMiss<'a>> {
    #[cfg(test)]
    CHECKS.with(|checks| checks.set(checks.get() + 1));
    let read = Authority::of(namespace)?;
    // The separator is one ASCII byte, so the cut before it is on a character boundary.
    let separator = read.rest.chars().next_back().filter(|c| is_separator(*c))?;
    let stem = &read.rest[..read.rest.len() - separator.len_utf8()];
    if read.port.is_some() {
        return None;
    }
    let found = Authority::of(iri)?;
    if !same_scheme(found.scheme, read.scheme)
        || !found.host.eq_ignore_ascii_case(read.host)
        || !is_default_port(found.scheme, found.port)
    {
        return None;
    }
    let StemSpelling {
        after: after_stem,
        cased: path_cased,
        empty_segment,
    } = strip_stem(found.rest, stem)?;
    let local = after_stem.trim_start_matches(is_separator);
    let separators = &after_stem[..after_stem.len() - local.len()];
    // With no separator, a `local` that holds one of its own (or a query) is the rest of a longer
    // path in some other namespace, not a name in this one.
    if separators.is_empty() && local.contains(['#', '/', '?']) {
        return None;
    }
    let exact = !path_cased
        && !empty_segment
        && found.scheme == read.scheme
        && found.host == read.host
        && found.port.is_none()
        && separators.chars().eq([separator]);
    if exact {
        return None;
    }
    Some(NamespaceNearMiss {
        written: &iri[..iri.len() - local.len()],
        local,
        path_cased,
    })
}

#[cfg(test)]
thread_local! {
    /// The calls of [`namespace_near_miss`] this thread has made, counted in test builds only.
    static CHECKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Run `run` and return how many near-miss checks it made on this thread, with its result: the
/// measure a caller's tests hold it to where it can rule a key out before asking (a count, the
/// same on every run and every host, never elapsed time).
#[cfg(test)]
pub(crate) fn checks_made_by<R>(run: impl FnOnce() -> R) -> (u64, R) {
    CHECKS.with(|checks| checks.set(0));
    let result = run();
    (CHECKS.with(std::cell::Cell::get), result)
}

/// An IRI of the form `scheme://authority…`, cut at its authority.
struct Authority<'a> {
    /// Everything before the first `://`.
    scheme: &'a str,
    /// The authority up to its first `:`, user information included where there is any.
    host: &'a str,
    /// What follows the host's `:`, when the authority has one.
    port: Option<&'a str>,
    /// Everything after the authority: the path, a query and a fragment.
    rest: &'a str,
}

impl<'a> Authority<'a> {
    /// `iri` cut at its authority, or `None` when it has no `://`. The authority is read up to
    /// the first `/` or `#`. RFC 3986 §3.2 ends it at a `?` as well; an IRI with a query there is
    /// no near miss under either reading (its host, or what follows its path, holds the `?`), so
    /// the `?` is not looked for. Nothing is validated: a part that is no scheme or no host simply
    /// equals no namespace's.
    fn of(iri: &'a str) -> Option<Self> {
        let (scheme, after) = iri.split_once("://")?;
        let end = after.find(['/', '#']).unwrap_or(after.len());
        let (authority, rest) = after.split_at(end);
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        Some(Self {
            scheme,
            host,
            port,
            rest,
        })
    }
}

/// Whether `c` ends a namespace IRI: `#` or `/`.
fn is_separator(c: char) -> bool {
    matches!(c, '#' | '/')
}

/// Whether `scheme` is `http` or `https`, in any letter case.
fn is_web_scheme(scheme: &str) -> bool {
    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
}

/// Whether a document could have meant `read` by `found`: the same scheme in any letter case, or
/// `http` for `https` or the reverse.
fn same_scheme(found: &str, read: &str) -> bool {
    found.eq_ignore_ascii_case(read) || (is_web_scheme(found) && is_web_scheme(read))
}

/// Whether `port` is no port under `scheme`: absent, empty, `80` under `http` or `443` under
/// `https` (RFC 3986 §3.2.3).
fn is_default_port(scheme: &str, port: Option<&str>) -> bool {
    match port {
        None | Some("") => true,
        Some("80") => scheme.eq_ignore_ascii_case("http"),
        Some("443") => scheme.eq_ignore_ascii_case("https"),
        Some(_) => false,
    }
}

#[cfg(test)]
#[path = "namespace_near_miss_tests.rs"]
mod tests;
