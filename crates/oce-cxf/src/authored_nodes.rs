//! What the authored bytes say of the `@graph` nodes that the parsed DTO cannot: the keys each
//! node was written with, repeats kept, and the value of each key that may name a modeled
//! property, as the document wrote it (issues #383, #751 and #890).
//!
//! The DTO holds a key no field models as its canonical text ([`crate::JsonText`]): an object's
//! members sorted by key. That is what such a key is held as. It is not what a modeled field's
//! reader reads: the readers see each member as written. So the property-key rewrite reads the
//! value of a key that names a modeled property from what this pass writes down of it, never from
//! the canonical text, and the value meets the reader the compact spelling's value meets, token
//! for token (issue #890: read from the canonical text, which then kept the last of a member
//! written twice, such a member reached the reader once and the value loaded where the compact
//! spelling's was refused). Since issues #898 and #899 [`crate::parse_document`] refuses a
//! document that writes any member twice, so the keys and values this pass reads for
//! [`crate::import_cxf`] never repeat one; it still keeps a repeat as written for any caller.
//!
//! **One pass.** [`AuthoredGraph::read`] reads the document once, as the parse did: every key of a
//! node is kept, and every value is skipped by its syntax alone (`serde_json`'s `ignore_value`),
//! except the value of a key the caller names, which is written down by [`AsWritten`]. The caller
//! names a key by what it expands to, so a document with no such key costs the pass what it cost
//! before it wrote anything down.
//!
//! **As written.** [`AsWritten`] writes each token as `serde_json` writes it, in the order read:
//! an object's members in the order written, a repeated key each time, an array's elements in
//! order, every scalar through `serde_json`'s own writer. Read back by `serde_json`, the text gives
//! a reader the same tokens with the same values as the document's own bytes gave it: a string is
//! the same string however it was escaped, and a number the same `u64`, `i64` or `f64`, bit for
//! bit (this workspace builds `serde_json` with `float_roundtrip`, as [`crate::JsonText`] needs
//! too). `authored_nodes_tests.rs` holds the two token streams equal over hostile input. The text
//! nests as deep as the document did, which the parse held to `serde_json`'s 127 levels.
//!
//! `serde_json`'s `raw_value` feature, which would hand over the document's own bytes, is not
//! used: it changes what `serde_json::Value` reads in every crate of a build that turns it on
//! (GitHub #882).

use std::fmt;

use serde::de::{self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::dto_read::{Field, Key};
use crate::json_text_read::write_scalar;

/// The value of one key a node was written with, as the document wrote it.
struct AuthoredValue {
    /// The node's position in `@graph`.
    node: usize,
    /// The key's position among the node's keys as written.
    key: usize,
    /// The value as written ([`AsWritten`]), held with no spare room.
    text: Box<str>,
}

/// What the authored bytes say of the nodes of the first top-level `@graph`.
pub(crate) struct AuthoredGraph {
    /// Each node's keys in the order written, repeats kept, in `@graph` order.
    keys: Vec<Vec<String>>,
    /// The values written down, in `@graph` order and then in key order.
    values: Vec<AuthoredValue>,
}

impl AuthoredGraph {
    /// Read the nodes of `raw`, writing down the value of every key for which `named` is true.
    ///
    /// `None` when `raw` is no JSON object whose `@graph` is a list of objects, which a document
    /// [`crate::parse_document`] read always is.
    pub(crate) fn read(raw: &[u8], named: &dyn Fn(&str) -> bool) -> Option<Self> {
        let mut deserializer = serde_json::Deserializer::from_slice(raw);
        let graph = DocumentScan { named }.deserialize(&mut deserializer).ok()?;
        deserializer.end().ok()?;
        Some(graph)
    }

    /// The keys the node at `index` was written with, in the order written; none past the list.
    pub(crate) fn keys(&self, index: usize) -> &[String] {
        self.keys.get(index).map_or(&[], Vec::as_slice)
    }

    /// The value the node at `index` wrote under `key`, as written, when it was written down. A
    /// key a node writes twice is refused before anything asks for its value.
    pub(crate) fn value(&self, index: usize, key: &str) -> Option<&str> {
        let keys = self.keys(index);
        let first = self.values.partition_point(|value| value.node < index);
        self.values
            .get(first..)?
            .iter()
            .take_while(|value| value.node == index)
            .find(|value| keys.get(value.key).is_some_and(|written| written == key))
            .map(|value| &*value.text)
    }
}

/// The top-level object: its first `@graph` read, every other key skipped.
struct DocumentScan<'n> {
    named: &'n dyn Fn(&str) -> bool,
}

impl<'de> DeserializeSeed<'de> for DocumentScan<'_> {
    type Value = AuthoredGraph;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<AuthoredGraph, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for DocumentScan<'_> {
    type Value = AuthoredGraph;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<AuthoredGraph, A::Error> {
        let mut graph = None;
        while let Some(key) = map.next_key_seed(Key { names: &["@graph"] })? {
            match key {
                Field::Named(_) => {
                    if graph.is_some() {
                        return Err(de::Error::duplicate_field("@graph"));
                    }
                    graph = Some(map.next_value_seed(GraphScan { named: self.named })?);
                }
                Field::Other(_) => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        graph.ok_or_else(|| de::Error::missing_field("@graph"))
    }
}

/// The `@graph` list: each node's keys, and the values written down.
struct GraphScan<'n> {
    named: &'n dyn Fn(&str) -> bool,
}

impl<'de> DeserializeSeed<'de> for GraphScan<'_> {
    type Value = AuthoredGraph;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<AuthoredGraph, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for GraphScan<'_> {
    type Value = AuthoredGraph;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a list of nodes")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<AuthoredGraph, A::Error> {
        let mut graph = AuthoredGraph {
            keys: Vec::new(),
            values: Vec::new(),
        };
        while let Some(keys) = seq.next_element_seed(NodeScan {
            named: self.named,
            node: graph.keys.len(),
            values: &mut graph.values,
        })? {
            graph.keys.push(keys);
        }
        Ok(graph)
    }
}

/// One node: its keys in the order written, and the value of each named key written down.
struct NodeScan<'n, 'v> {
    named: &'n dyn Fn(&str) -> bool,
    node: usize,
    values: &'v mut Vec<AuthoredValue>,
}

impl<'de> DeserializeSeed<'de> for NodeScan<'_, '_> {
    type Value = Vec<String>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<String>, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for NodeScan<'_, '_> {
    type Value = Vec<String>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<String>, A::Error> {
        let mut keys = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            if (self.named)(&key) {
                let mut text = Vec::new();
                map.next_value_seed(AsWritten(&mut text))?;
                let text = String::from_utf8(text).map_err(de::Error::custom)?;
                self.values.push(AuthoredValue {
                    node: self.node,
                    key: keys.len(),
                    text: text.into_boxed_str(),
                });
            } else {
                map.next_value::<IgnoredAny>()?;
            }
            keys.push(key);
        }
        Ok(keys)
    }
}

/// Appends the value it reads to the buffer as the document wrote it: every token in the order
/// read, an object's members in the order written and a repeated key each time, each scalar as
/// `serde_json` writes it. See the module documentation for what reading the text back gives.
pub(crate) struct AsWritten<'a>(pub(crate) &'a mut Vec<u8>);

impl<'de> DeserializeSeed<'de> for AsWritten<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for AsWritten<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any valid JSON value")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<(), E> {
        write_scalar(self.0, &value)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<(), E> {
        write_scalar(self.0, &value)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<(), E> {
        write_scalar(self.0, &value)
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<(), E> {
        write_scalar(self.0, &value)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        write_scalar(self.0, value)
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        self.0.extend_from_slice(b"null");
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let out = self.0;
        out.push(b'[');
        let mut first = true;
        loop {
            if !first {
                out.push(b',');
            }
            if seq.next_element_seed(AsWritten(out))?.is_none() {
                if !first {
                    // The separator written for an element that did not come.
                    out.pop();
                }
                break;
            }
            first = false;
        }
        out.push(b']');
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let out = self.0;
        out.push(b'{');
        let mut first = true;
        while let Some(key) = map.next_key::<String>()? {
            if !first {
                out.push(b',');
            }
            write_scalar(out, key.as_str())?;
            out.push(b':');
            map.next_value_seed(AsWritten(out))?;
            first = false;
        }
        out.push(b'}');
        Ok(())
    }
}

#[cfg(test)]
#[path = "authored_nodes_tests.rs"]
mod tests;
