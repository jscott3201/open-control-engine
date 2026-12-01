//! The per-document node-count budget of [`crate::import_cxf`] (issue #808).
//!
//! The reader holds every `@graph` element as a [`Node`](crate::dto::Node), a fixed 672 bytes
//! whatever the element writes, and `{}` is three bytes of document. The parse grows the node
//! array by doubling, so while it reads the array holds up to three nodes' room for each node
//! read. A node therefore costs the read 550 to 672 times its bytes when it is `{}`, about three
//! times what any other content costs (nested maps in a node's pass-through keys, the next most
//! costly, about 177 times; issue #847), and the 8 MiB facade admission alone would let 2.8
//! million of them through, a read of about 4.2 GB.
//!
//! [`MAX_DOCUMENT_NODES`] bounds them. The count is taken before the document is parsed, by a
//! pass over the bytes that builds no node: each element is skipped by its JSON syntax as it is
//! read, and the pass holds one byte for each level of nesting it is inside. So a document past
//! the budget is refused at the cost of the pass and its one diagnostic, and none of its nodes is
//! built. Only the first top-level `@graph` is counted: the parse refuses a second one as a
//! duplicate key before reading any of its elements.
//!
//! The order with the parse's own refusals. The count checks JSON syntax alone (serde_json's
//! `ignore_value`): it reads past invalid UTF-8 in a string, a `\u` escape that is a lone
//! surrogate, a number out of range, nesting deeper than the parse's 128 levels and an element of
//! the wrong shape, all of which only the parse refuses. So a document is refused for the budget
//! exactly when its first `@graph` lists a node past the budget before any syntax error, whatever
//! its elements hold. A syntax error before that node, or a document that is no JSON object, is
//! left to the parse, which reports it having built at most the nodes counted.

use std::cell::Cell;
use std::fmt;

use oce_diag::{DiagCode, Diagnostic};
use serde::Deserializer;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::CxfError;

/// The most `@graph` nodes one [`crate::import_cxf`] reads: 65,536 (2^16; issue #808, owner ruling
/// of 2026-12-01).
///
/// The measured basis. No tracked or `open-control-library` document lists more than 1,082
/// nodes (`cooling_only_controller.jsonld`), so the budget is about 60 times that. Every tracked
/// document of 200 nodes or more spends 353 to 684 bytes of document a node, and every other one
/// but a six-node fixture at least 140: a document of the densest of them grown to the facade's
/// 8 MiB admission lists about 59,500 nodes. So the budget binds only a document whose nodes
/// average under 128 bytes. A power of two, so the parse's node array, which grows by doubling,
/// never holds room for more than the budget: the nodes cost a read at most
/// (2^15 + 2^16) × 672 bytes, 66,060,288 (63 MiB), while the array grows to its last size.
///
/// Crossing it is one [`DiagCode::ResourceLimitExceeded`] error with no subject, before the
/// document is parsed.
pub const MAX_DOCUMENT_NODES: usize = 1 << 16;

/// Refuse `bytes` when its `@graph` lists more than [`MAX_DOCUMENT_NODES`] nodes.
///
/// # Errors
/// [`CxfError::Validation`] carrying the one budget error.
pub(crate) fn refuse_past_budget(bytes: &[u8]) -> Result<(), CxfError> {
    refuse_past(bytes, MAX_DOCUMENT_NODES)
}

/// Refuse `bytes` when its `@graph` lists more than `limit` nodes.
fn refuse_past(bytes: &[u8], limit: usize) -> Result<(), CxfError> {
    if graph_exceeds(bytes, limit) {
        Err(CxfError::Validation(vec![too_many_nodes(limit)]))
    } else {
        Ok(())
    }
}

/// Whether the first top-level `@graph` of `bytes` lists more than `limit` elements, counted
/// without building any (the pass holds one byte for each level of nesting it is inside). The
/// count stops at the first element past `limit`, and at anything the pass cannot read (a syntax
/// error, no object, a `@graph` that is no array), which the parse that follows reports.
fn graph_exceeds(bytes: &[u8], limit: usize) -> bool {
    let exceeded = Cell::new(false);
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    // Every error ends the count, the budget's own included; only `exceeded` is read.
    let _ = reader.deserialize_map(Document {
        limit,
        exceeded: &exceeded,
    });
    exceeded.get()
}

/// The budget's refusal.
fn too_many_nodes(limit: usize) -> Diagnostic {
    Diagnostic::error(
        DiagCode::ResourceLimitExceeded,
        format!(
            "CXF @graph lists more than {limit} nodes, the most one document may hold: the reader \
             holds each node whole whatever it writes, so it counts them before it builds any. \
             Remedy: split the model."
        ),
    )
}

/// The top-level object: every key skipped but the first `@graph`, whose elements are counted.
struct Document<'a> {
    limit: usize,
    exceeded: &'a Cell<bool>,
}

impl<'de> Visitor<'de> for Document<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a CXF document")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(graph) = map.next_key_seed(IsGraph)? {
            if graph {
                // A second `@graph` is the parse's duplicate key, refused before its elements.
                return map.next_value_seed(Elements {
                    limit: self.limit,
                    exceeded: self.exceeded,
                });
            }
            map.next_value::<IgnoredAny>()?;
        }
        Ok(())
    }
}

/// A top-level key, read as whether it is `@graph` (after JSON unescaping, as the parse reads it).
struct IsGraph;

impl<'de> DeserializeSeed<'de> for IsGraph {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for IsGraph {
    type Value = bool;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a key")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<bool, E> {
        Ok(key == "@graph")
    }
}

/// The `@graph` array, counted element by element; the element past `limit` ends the count.
struct Elements<'a> {
    limit: usize,
    exceeded: &'a Cell<bool>,
}

impl<'de> DeserializeSeed<'de> for Elements<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Elements<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the @graph array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let mut nodes: usize = 0;
        while seq.next_element::<IgnoredAny>()?.is_some() {
            nodes += 1;
            if nodes > self.limit {
                self.exceeded.set(true);
                return Err(de::Error::custom("past the node budget"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "node_budget_tests.rs"]
mod tests;
