//! The nodes of a document by `@id`, for lookup only: no caller can walk it, so no hash order
//! reaches the output.
//!
//! A lookup hashes the whole `@id` it is given and compares it with the one it finds, so a pass
//! that asks for the same long `@id` once per edge costs edges × its length. Every lookup goes
//! through [`NodeMap::get`], where the cost tests of this crate count it
//! ([`crate::work::read_text`]; issue #1469).

use std::collections::HashMap;

use crate::dto::Node;
use crate::work;

/// What the document holds for each `@id`: its node, unless `V` says otherwise.
#[derive(Debug)]
pub(crate) struct NodeMap<'a, V = &'a Node>(HashMap<&'a str, V>);

impl<'a, V> NodeMap<'a, V> {
    /// The map that finds what `nodes` holds.
    pub(crate) fn of(nodes: HashMap<&'a str, V>) -> Self {
        Self(nodes)
    }

    /// What `iri` identifies, if the document holds it: one read of the whole text.
    pub(crate) fn get(&self, iri: &str) -> Option<&V> {
        work::read_text(iri);
        self.0.get(iri)
    }

    /// Whether the document holds `iri`, at the cost of [`Self::get`].
    pub(crate) fn contains_key(&self, iri: &str) -> bool {
        self.get(iri).is_some()
    }

    /// The same map holding `held` of each value.
    pub(crate) fn map<W>(self, held: impl Fn(V) -> W) -> NodeMap<'a, W> {
        self.0
            .into_iter()
            .map(|(iri, value)| (iri, held(value)))
            .collect()
    }
}

impl<V> Default for NodeMap<'_, V> {
    /// The map of a document without nodes.
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<'a, V> FromIterator<(&'a str, V)> for NodeMap<'a, V> {
    fn from_iter<I: IntoIterator<Item = (&'a str, V)>>(nodes: I) -> Self {
        Self(nodes.into_iter().collect())
    }
}

/// What a test names by an `@id` its document holds.
#[cfg(test)]
impl<V> std::ops::Index<&str> for NodeMap<'_, V> {
    type Output = V;

    fn index(&self, iri: &str) -> &V {
        self.get(iri).expect("the document holds the node")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::{Counts, counted_within};

    #[test]
    fn a_lookup_reads_the_whole_iri_once_whether_or_not_it_is_held() {
        let map: NodeMap<'_, usize> = [("urn:held", 7)].into_iter().collect();
        for (iri, held) in [("urn:held", Some(&7)), ("urn:missing", None)] {
            let one_read = Counts {
                lookups: 1,
                bytes: iri.len(),
                ..Counts::default()
            };
            assert_eq!(
                counted_within(one_read, || map.get(iri)),
                (held, one_read),
                "{iri}"
            );
            assert_eq!(
                counted_within(one_read, || map.contains_key(iri)),
                (held.is_some(), one_read),
                "{iri}"
            );
        }
    }
}
