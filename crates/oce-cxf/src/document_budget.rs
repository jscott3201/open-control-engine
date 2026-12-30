//! The budgets [`crate::import_cxf`] counts before it parses a document (issues #808, #847).
//!
//! The reader holds what a document writes in slots of a fixed size whatever the document spends
//! on it: a `@graph` element is a [`Node`](crate::dto::Node) of 496 bytes even when it is `{}`, an
//! element of a value list or a reference a slot of 32 bytes even when it is `0,`, and a key no
//! field models a member of 32 bytes and its text on a holder that had none (before issue #875 a
//! non-empty JSON object in such a key was a map node of 632 bytes even when it was `{"":0}`).
//! Each costs the read
//! tens to hundreds of times its bytes (up to three times that while a list grows by doubling and
//! is shrunk), so the facade's 8 MiB admission alone let a read reach gigabytes. Three budgets
//! bound them:
//!
//! - [`MAX_DOCUMENT_NODES`]: the elements of the first top-level `@graph` (issue #808);
//! - [`MAX_DOCUMENT_LIST_ELEMENTS`]: the elements of the lists the DTO models, `@type`,
//!   `S231:label`, the seven edges and `S231:value`, `min`, `max` and `nominal`, with every list
//!   nested in a value's list (issue #847);
//! - [`MAX_DOCUMENT_JSON_VALUES`]: the values the reader holds as plain JSON (as canonical text,
//!   a [`JsonText`](crate::JsonText), since issue #875), with every value inside them: the `@context`'s members or elements, the value of every key no
//!   field models on the document, on a node, on a reference or on a typed literal, the extra
//!   keys of a term's typed literal or IRI node, and a term of no modeled shape (issue #847).
//!
//! They are counted by one pass over the bytes that builds nothing the reader holds: a value the
//! counts need not look inside is skipped by its syntax alone (serde_json's `ignore_value`), and
//! one they look inside is read token by token and dropped. So a document past a budget is refused
//! at the cost of the pass and its one diagnostic, before any node is built.
//!
//! The pass has one buffer, `serde_json`'s scratch, which it reuses for the decoded text of a key or
//! a string that holds an escape, for the digits of a number too long for 64 bits, and for a byte
//! for each list or object open in a value it skips. The buffer grows by doubling with the old room
//! and the new held at once, so beside the diagnostic a refusal can cost up to three times the
//! longest of these, and so of the document (measured in `oce-api`'s `cxf_node_cost.rs`).
//!
//! The order with the parse's own refusals. Each count reads what it looks inside exactly as the
//! parse reads it, and everything else by syntax alone. So it reads past invalid UTF-8 in a
//! string, a `\u` escape that is a lone surrogate and a number out of range where it skips (an
//! `@id`, a modeled scalar, a member of a typed literal or a reference that the DTO models), all
//! of which only the parse refuses. Where it looks inside (a value held as plain JSON, a list, a
//! node, the `@context`), such a token, or nesting past the parse's 127 levels, ends the count
//! exactly where it ends the parse, which then refuses it having built only what the counts
//! covered. A document is refused for a budget when the budget is crossed before any of those and
//! before any syntax error, whatever comes after; a syntax error before that point, or a document
//! that is no JSON object, is left to the parse. Only the first top-level `@graph` and the first
//! `@context` are counted: the parse refuses a second one as a duplicate key before reading it,
//! and the count ends there too.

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
/// (2^15 + 2^16) × 496 bytes, 48,758,784 (46.5 MiB), while the array grows to its last size.
///
/// Crossing it is one [`DiagCode::ResourceLimitExceeded`] error with no subject, before the
/// document is parsed.
pub const MAX_DOCUMENT_NODES: usize = 1 << 16;

/// The most elements the lists the DTO models may hold in one [`crate::import_cxf`]: 1,048,576
/// (2^20), the resolver's per-document array element budget, counted before the document is
/// parsed over every list the DTO models (issue #847, owner ruling of 2026-12-01: the number
/// stays, since a year of 15-minute multi-column `TimeTable` data is 140,000 to 320,000
/// elements, and the wider scope is kept).
///
/// Counted: each element of an array written as the value of `@type`, `S231:label`,
/// `S231:hasInput`, `S231:hasOutput`, `S231:hasParameter`, `S231:hasConstant`,
/// `S231:containsBlock`, `S231:hasInstance`, `S231:isConnectedTo`, `S231:value`, `S231:min`,
/// `S231:max` or `S231:nominal` on a node of the first `@graph`, and each element of an array
/// nested in a `value`, `min`, `max` or `nominal` array, at any depth. Each element is held in a
/// slot of its own (a [`CxfValue`](crate::dto::CxfValue) of 32 bytes, 72 before issue #864, a
/// reference of 32, 48 before issue #875, a string of 24), and a list grows by doubling and is
/// then shrunk to its length, which holds the old room and the new at once: so lists that are not
/// nested cost a read at most room for 2 × 2^20 slots of 32 bytes, 67,108,864 (64 MiB), while the
/// largest is shrunk. A list nested in a value's is read while each list around it keeps the room
/// it grew to, so nested lists cost at most room for 2.5 × 2^20 slots, 83,886,080 (issue #1502).
/// Once read, all hold at most 2^20 slots.
/// The resolver already refused a document whose array parameters expand past the same number of
/// elements, but only after the parse had built every list; a list the resolver does not expand (on
/// a `min`, on a node nothing lists) was bounded by nothing but the admission. One count covers
/// every list, so a document's references leave its array parameters less room: an array written
/// out beside reference lists of `r` elements has 2^20 − `r` left. No tracked or
/// `open-control-library` document writes more than 1,350 such elements
/// (`oce-author`'s emitted `multizone_vav_relief_fan_group`), nor a value list longer than 8.
///
/// Crossing it is one [`DiagCode::ResourceLimitExceeded`] error with no subject, before the
/// document is parsed.
pub const MAX_DOCUMENT_LIST_ELEMENTS: usize = crate::arrays::MAX_DOCUMENT_ARRAY_ELEMENTS;

/// The most values one [`crate::import_cxf`] may hold as plain JSON (canonical text): 65,536
/// (2^16), counted before the document is parsed (issue #847, owner ruling of 2026-12-01).
///
/// Counted, with every value inside each (each element of an array and the value of each member
/// of an object, at any depth): each member of the `@context` object or element of the
/// `@context` array; the value of each key no field models on the document, on a node of the
/// first `@graph`, on a reference (an edge's or `isOfDataType`'s object, beside its `@id`) and on
/// a typed literal in a `value`, `min`, `max` or `nominal` (beside its `@value` and `@type`); the
/// extra keys of a term's (`unit`, `quantity`, `displayUnit`) typed literal or IRI node; and a term
/// in no modeled shape, itself and what it holds. A repeated key counts each time it is written.
///
/// Each costs the read its text, and a key no field models a member of 32 bytes on its holder
/// (issue #875): measured, 9 to 14 bytes a value for maps nested 100 deep, 4 to 6 for `{"":0}`
/// objects, 2 to 5 for a list of zeros, and 836,159 bytes for nested maps that fill the budget.
/// When the budget was set each non-empty object was a `serde_json::Value` map node of 632
/// bytes, a value cost the read about what a node does (626 to 643 bytes for the nested maps,
/// 41.0 MB at the budget), and the number was chosen as the node budget's for that reason; it
/// stays (owner ruling of 2026-12-01). The measured basis: no tracked or `open-control-library`
/// model holds more than 332 (the vendored G36 translations), and no document more than 2,198
/// (the vendored `CXF-Core.jsonld` vocabulary): the budget is about 30 times that.
///
/// Crossing it is one [`DiagCode::ResourceLimitExceeded`] error with no subject, before the
/// document is parsed.
pub const MAX_DOCUMENT_JSON_VALUES: usize = 1 << 16;

/// Refuse `bytes` when it is past [`MAX_DOCUMENT_NODES`], [`MAX_DOCUMENT_LIST_ELEMENTS`] or
/// [`MAX_DOCUMENT_JSON_VALUES`], whichever it crosses first.
///
/// # Errors
/// [`CxfError::Validation`] carrying the one budget error.
pub(crate) fn refuse_past_budget(bytes: &[u8]) -> Result<(), CxfError> {
    refuse_past(bytes, Limits::DOCUMENT)
}

/// The three limits a pass counts against.
#[derive(Clone, Copy, Debug)]
struct Limits {
    /// The most `@graph` nodes.
    nodes: usize,
    /// The most modeled list elements.
    list_elements: usize,
    /// The most values held as plain JSON.
    json_values: usize,
}

impl Limits {
    /// The budgets [`crate::import_cxf`] applies.
    const DOCUMENT: Limits = Limits {
        nodes: MAX_DOCUMENT_NODES,
        list_elements: MAX_DOCUMENT_LIST_ELEMENTS,
        json_values: MAX_DOCUMENT_JSON_VALUES,
    };
}

/// Which budget a document crossed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Budget {
    /// [`Limits::nodes`].
    Nodes,
    /// [`Limits::list_elements`].
    ListElements,
    /// [`Limits::json_values`].
    JsonValues,
}

/// Refuse `bytes` when it crosses one of `limits`.
fn refuse_past(bytes: &[u8], limits: Limits) -> Result<(), CxfError> {
    match crossed(bytes, limits) {
        Some(budget) => Err(CxfError::Validation {
            diagnostics: vec![refusal(budget, limits)],
        }),
        None => Ok(()),
    }
}

/// The budget `bytes` crosses first, counted without building anything the reader holds, or
/// `None`. The count stops at the first value past a limit, and at anything it cannot read (a
/// syntax error, a value the parse refuses where the count looks inside, no object), which the
/// parse that follows reports.
fn crossed(bytes: &[u8], limits: Limits) -> Option<Budget> {
    let tally = Tally {
        limits,
        counts: [Cell::new(0), Cell::new(0), Cell::new(0)],
        crossed: Cell::new(None),
    };
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    // Every error ends the count, a budget's own included; only `crossed` is read.
    let _ = reader.deserialize_map(DocumentCount(&tally));
    tally.crossed.get()
}

/// The nodes, list elements and JSON values the pass counts in `bytes`, against no limit: what the
/// tests compare with a count made another way.
#[cfg(test)]
fn counted(bytes: &[u8]) -> [usize; 3] {
    let tally = Tally {
        limits: Limits {
            nodes: usize::MAX,
            list_elements: usize::MAX,
            json_values: usize::MAX,
        },
        counts: [Cell::new(0), Cell::new(0), Cell::new(0)],
        crossed: Cell::new(None),
    };
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    let _ = reader.deserialize_map(DocumentCount(&tally));
    tally.counts.each_ref().map(Cell::get)
}

/// A budget's refusal.
fn refusal(budget: Budget, limits: Limits) -> Diagnostic {
    let message = match budget {
        Budget::Nodes => format!(
            "CXF @graph lists more than {} nodes, the most one document may hold: the reader \
             holds each node whole whatever it writes, so it counts them before it builds any. \
             Remedy: split the model.",
            limits.nodes
        ),
        Budget::ListElements => format!(
            "CXF document's lists hold more than {} elements, the most one document may hold \
             in @type, S231:label, the edges and S231:value, min, max and nominal: the reader \
             holds each element in a slot of its own, so it counts them before it builds any. \
             Remedy: split the model.",
            limits.list_elements
        ),
        Budget::JsonValues => format!(
            "CXF document holds more than {} values as plain JSON, the most one document may \
             hold in its @context, in keys no field models and in terms of no modeled shape: \
             the reader keeps each as text to write it back, so it counts them before it \
             reads any. Remedy: remove annotations the engine does not read.",
            limits.json_values
        ),
    };
    Diagnostic::error(DiagCode::ResourceLimitExceeded, message)
}

/// The running counts of one pass.
struct Tally {
    /// The limits counted against.
    limits: Limits,
    /// Nodes, list elements and JSON values counted so far, in [`Budget`] order.
    counts: [Cell<usize>; 3],
    /// The budget crossed, once one is.
    crossed: Cell<Option<Budget>>,
}

impl Tally {
    /// Count `n` more against `budget`, ending the pass with an error once it is crossed.
    fn count<E: de::Error>(&self, budget: Budget, n: usize) -> Result<(), E> {
        let (index, limit) = match budget {
            Budget::Nodes => (0, self.limits.nodes),
            Budget::ListElements => (1, self.limits.list_elements),
            Budget::JsonValues => (2, self.limits.json_values),
        };
        let total = self.counts[index].get().saturating_add(n);
        self.counts[index].set(total);
        if total > limit {
            self.crossed.set(Some(budget));
            return Err(E::custom("past a document budget"));
        }
        Ok(())
    }
}

/// Read past every scalar, and past a list by its syntax: the visits of a count that looks only
/// inside an object.
macro_rules! scalars_and_lists_read_past {
    () => {
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<(), E> {
            Ok(())
        }

        fn visit_i64<E: de::Error>(self, _: i64) -> Result<(), E> {
            Ok(())
        }

        fn visit_u64<E: de::Error>(self, _: u64) -> Result<(), E> {
            Ok(())
        }

        fn visit_f64<E: de::Error>(self, _: f64) -> Result<(), E> {
            Ok(())
        }

        fn visit_str<E: de::Error>(self, _: &str) -> Result<(), E> {
            Ok(())
        }

        fn visit_unit<E: de::Error>(self) -> Result<(), E> {
            Ok(())
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(())
        }
    };
}

/// Read past every scalar: the visits of a count that looks only inside containers.
macro_rules! scalars_read_past {
    () => {
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<(), E> {
            Ok(())
        }

        fn visit_i64<E: de::Error>(self, _: i64) -> Result<(), E> {
            Ok(())
        }

        fn visit_u64<E: de::Error>(self, _: u64) -> Result<(), E> {
            Ok(())
        }

        fn visit_f64<E: de::Error>(self, _: f64) -> Result<(), E> {
            Ok(())
        }

        fn visit_str<E: de::Error>(self, _: &str) -> Result<(), E> {
            Ok(())
        }

        fn visit_unit<E: de::Error>(self) -> Result<(), E> {
            Ok(())
        }
    };
}

/// A key a pass compares, read as the parse reads it (after JSON unescaping), as raw bytes: the
/// pass checks neither UTF-8 nor a `\u` escape's code point in a key.
struct KeyBytes;

impl<'de> DeserializeSeed<'de> for KeyBytes {
    type Value = Name;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Name, D::Error> {
        deserializer.deserialize_bytes(self)
    }
}

impl<'de> Visitor<'de> for KeyBytes {
    type Value = Name;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a key")
    }

    fn visit_bytes<E: de::Error>(self, key: &[u8]) -> Result<Name, E> {
        Ok(Name::of(key))
    }
}

/// What a key names for the counts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    /// `@graph`.
    Graph,
    /// `@context`.
    Context,
    /// A node's key whose value is a list of strings or one string: `@type`, `S231:label`.
    Strings,
    /// An edge: a reference or a list of references.
    Edge,
    /// `S231:isOfDataType`: one reference.
    Reference,
    /// `S231:value`, `min`, `max`, `nominal`.
    Literal,
    /// `S231:unit`, `quantity`, `displayUnit`.
    Term,
    /// `@id` and the node's other modeled scalars.
    Scalar,
    /// Any other key.
    Other,
}

impl Name {
    /// The name of `key`, as the parse reads it, on a node (a top-level key that is neither
    /// `@graph` nor `@context` is read as [`Name::Other`] whatever it names).
    fn of(key: &[u8]) -> Name {
        match key {
            b"@graph" => Name::Graph,
            b"@context" => Name::Context,
            b"@type" | b"S231:label" => Name::Strings,
            b"S231:hasInput"
            | b"S231:hasOutput"
            | b"S231:hasParameter"
            | b"S231:hasConstant"
            | b"S231:containsBlock"
            | b"S231:hasInstance"
            | b"S231:isConnectedTo" => Name::Edge,
            b"S231:isOfDataType" => Name::Reference,
            b"S231:value" | b"S231:min" | b"S231:max" | b"S231:nominal" => Name::Literal,
            b"S231:unit" | b"S231:quantity" | b"S231:displayUnit" => Name::Term,
            b"@id"
            | b"S231:accessSpecifier"
            | b"S231:isFinal"
            | b"S231:isArray"
            | b"S231:numberDimensions"
            | b"S231:sizeOfDimensions"
            | b"S231:hasFmuPath"
            | b"S231:isConditionalComponent"
            | b"S231:conditionalExpression"
            | b"S231:isReplaceable" => Name::Scalar,
            _ => Name::Other,
        }
    }
}

/// The top-level object: the first `@graph`'s nodes and the first `@context` counted, every other
/// key's value counted as plain JSON.
struct DocumentCount<'t>(&'t Tally);

impl<'de> Visitor<'de> for DocumentCount<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a CXF document")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let (mut graph, mut context) = (false, false);
        while let Some(name) = map.next_key_seed(KeyBytes)? {
            match name {
                // A second `@graph` or `@context` is the parse's duplicate key, refused before
                // its value is read.
                Name::Graph if graph => return Err(de::Error::custom("a second @graph")),
                Name::Context if context => return Err(de::Error::custom("a second @context")),
                Name::Graph => {
                    graph = true;
                    map.next_value_seed(Nodes(self.0))?;
                }
                Name::Context => {
                    context = true;
                    map.next_value_seed(Inside(self.0))?;
                }
                _ => map.next_value_seed(Held(self.0))?,
            }
        }
        Ok(())
    }
}

/// The `@graph` array, counted node by node.
struct Nodes<'t>(&'t Tally);

impl<'de> DeserializeSeed<'de> for Nodes<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Nodes<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the @graph array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(NodeCount(self.0))?.is_some() {}
        Ok(())
    }
}

/// One `@graph` element: counted as a node before it is read, then its keys counted.
struct NodeCount<'t>(&'t Tally);

impl<'de> DeserializeSeed<'de> for NodeCount<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        self.0.count(Budget::Nodes, 1)?;
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for NodeCount<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a node")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let tally = self.0;
        while let Some(name) = map.next_key_seed(KeyBytes)? {
            match name {
                Name::Strings => map.next_value_seed(Strings(tally))?,
                Name::Edge => map.next_value_seed(Edges(tally))?,
                Name::Reference => map.next_value_seed(ReferenceCount(tally))?,
                Name::Literal => map.next_value_seed(LiteralCount(tally))?,
                Name::Term => map.next_value_seed(TermCount(tally))?,
                Name::Scalar => map.next_value::<IgnoredAny>().map(drop)?,
                Name::Graph | Name::Context | Name::Other => map.next_value_seed(Held(tally))?,
            }
        }
        Ok(())
    }

    // An element of no node's shape is refused by the parse; the count reads past it.
    scalars_and_lists_read_past!();
}

#[path = "document_budget_values.rs"]
mod values;
use values::{Edges, Held, Inside, LiteralCount, ReferenceCount, Strings, TermCount};

#[cfg(test)]
#[path = "document_budget_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "document_budget_values_tests.rs"]
mod value_tests;
