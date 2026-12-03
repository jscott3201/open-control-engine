//! How a [`JsonText`] is read: the canonical text written token by token, with no parsed value
//! built (issue #875).
//!
//! [`Canonical`] is driven by any deserializer and appends to one buffer what
//! `serde_json::to_string` writes for the `serde_json::Value` the same tokens build: every scalar
//! through `serde_json`'s own writer, an array's elements in order, an object's members sorted by
//! key with the last of a repeated key kept (a `serde_json::Map` is a `BTreeMap` in this build).
//! `json_text_tests.rs` holds the two equal over hostile input.
//!
//! **Cost.** The buffer is the text. An object's members are written where they are read and,
//! only when their keys are not already in strictly ascending order, moved into order once the
//! object ends: the object's own text is copied once more. Nesting is held to `serde_json`'s 127
//! levels by the deserializer that drives this, so a document costs at most 127 copies of its
//! bytes in moves, and one key list a member of each open object while it is read.

use std::fmt;

use serde::de::{self, Deserialize, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::Serialize;

use crate::json_text::JsonText;

/// Appends the canonical text of the value it reads to the buffer.
pub(crate) struct Canonical<'a>(pub(crate) &'a mut Vec<u8>);

/// Append `value`, a scalar, as `serde_json` writes it.
pub(crate) fn write_scalar<T: Serialize + ?Sized, E: de::Error>(
    out: &mut Vec<u8>,
    value: &T,
) -> Result<(), E> {
    serde_json::to_writer(out, value).map_err(E::custom)
}

/// Append the elements of `seq` as a JSON array.
pub(crate) fn write_seq<'de, A: SeqAccess<'de>>(
    out: &mut Vec<u8>,
    mut seq: A,
) -> Result<(), A::Error> {
    out.push(b'[');
    let mut first = true;
    loop {
        if !first {
            out.push(b',');
        }
        if seq.next_element_seed(Canonical(out))?.is_none() {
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

/// Append the members of `map` as a JSON object: sorted by key, the last of a repeated key kept.
fn write_map<'de, A: MapAccess<'de>>(out: &mut Vec<u8>, mut map: A) -> Result<(), A::Error> {
    out.push(b'{');
    let body = out.len();
    // Each member's key and where its text starts; a member ends where the next one's separator
    // is written.
    let mut members: Vec<(String, usize)> = Vec::new();
    let mut ascending = true;
    while let Some(key) = map.next_key::<String>()? {
        if let Some((last, _)) = members.last() {
            out.push(b',');
            ascending &= last.as_str() < key.as_str();
        }
        let start = out.len();
        write_scalar(out, key.as_str())?;
        out.push(b':');
        map.next_value_seed(Canonical(out))?;
        members.push((key, start));
    }
    if !ascending {
        reorder(out, body, &members);
    }
    out.push(b'}');
    Ok(())
}

/// Rewrite the members written from `body` to the end of `out` in key order, keeping the last of
/// each repeated key. `members` holds each member's key and start, in the order written.
fn reorder(out: &mut Vec<u8>, body: usize, members: &[(String, usize)]) {
    let end_of = |index: usize| {
        members
            .get(index + 1)
            .map_or(out.len(), |(_, start)| start - 1)
    };
    let mut order: Vec<usize> = (0..members.len()).collect();
    // Stable, so members of one key stay in the order written and the last is the last written.
    order.sort_by(|a, b| members[*a].0.cmp(&members[*b].0));
    let mut sorted = Vec::with_capacity(out.len() - body);
    for (position, &index) in order.iter().enumerate() {
        let repeated = order
            .get(position + 1)
            .is_some_and(|next| members[*next].0 == members[index].0);
        if repeated {
            continue;
        }
        if !sorted.is_empty() {
            sorted.push(b',');
        }
        sorted.extend_from_slice(&out[members[index].1..end_of(index)]);
    }
    out.truncate(body);
    out.extend_from_slice(&sorted);
}

impl<'de> DeserializeSeed<'de> for Canonical<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Canonical<'_> {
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
        // A number that is not finite is written `null`, as a `serde_json::Value` holds it.
        write_scalar(self.0, &value)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        write_scalar(self.0, value)
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        self.0.extend_from_slice(b"null");
        Ok(())
    }

    fn visit_none<E: de::Error>(self) -> Result<(), E> {
        self.visit_unit()
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<(), A::Error> {
        write_seq(self.0, seq)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<(), A::Error> {
        write_map(self.0, map)
    }
}

/// The text `write` wrote, as a [`JsonText`]. `write` appends only what the functions of this
/// module write, which is canonical text.
pub(crate) fn text_of<E: de::Error>(
    write: impl FnOnce(&mut Vec<u8>) -> Result<(), E>,
) -> Result<JsonText, E> {
    let mut out = Vec::new();
    write(&mut out)?;
    String::from_utf8(out)
        .map(JsonText::from_canonical)
        .map_err(E::custom)
}

impl<'de> Deserialize<'de> for JsonText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        text_of(|out| Canonical(out).deserialize(deserializer))
    }
}

#[cfg(test)]
#[path = "json_text_read_tests.rs"]
mod tests;
