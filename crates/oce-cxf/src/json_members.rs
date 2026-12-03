//! The keys of a JSON object that no field models, each with its value as text (issue #875).
//!
//! A [`JsonMembers`] stands where the DTO held a `BTreeMap<String, serde_json::Value>`: on the
//! document, a node, a reference, a typed literal and a term, and as the `@context` map. Such a
//! map cost its holder 24 bytes when empty, which is nearly always, and a map node of 632 bytes
//! for its first key. This one is a pointer, 8 bytes, that is null when there are no members, and
//! a list of 32 bytes a member otherwise: a key and a [`JsonText`].
//!
//! It reads as the map did, members in key order (byte order of the key, as `String` orders), one
//! member a key, with one difference: an object that writes a key twice, which the map read as
//! its last value, is refused (issues #898 and #899; [`crate::repeated_members`]).

use std::fmt;

use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::json_text::JsonText;
use crate::json_text_read::{text_of, write_scalar};
use crate::repeated_members::{self, Place};

/// One member: its key and its value's text.
pub(crate) type Member = (Box<str>, JsonText);

/// The members of a JSON object that no field models, each value held as its [`JsonText`].
///
/// It reads as a `BTreeMap<String, serde_json::Value>` did, members in key order (byte order of
/// the key) and one member a key, but an object that writes a key twice, which the map read as
/// its last value, is refused. It is one pointer, null when there are no members, and a list of
/// 32 bytes a member otherwise.
///
/// It is built by reading an object ([`Deserialize`]) or a member at a time ([`JsonMembers::insert`],
/// which replaces a key's value and returns the one replaced). It has no `FromIterator`: collecting
/// members could only keep one of two values under one key, and the reader never does.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct JsonMembers(
    /// `None` when there are no members, so an empty one allocates nothing; otherwise sorted by
    /// key, strictly ascending. Boxed so the holder pays one pointer.
    #[expect(
        clippy::box_collection,
        reason = "a thin pointer: nearly every holder has no members"
    )]
    Option<Box<Vec<Member>>>,
);

impl JsonMembers {
    /// No members.
    #[must_use]
    pub const fn new() -> Self {
        Self(None)
    }

    /// The members of `written`, an object at `place`, in the order written: sorted by key and
    /// held with no spare room. A key written more than once is reported to
    /// [`repeated_members`] with its count, in key order, and held once: inside
    /// [`crate::parse_document`] the repeat is recorded and the document refused, so the member
    /// held is never read.
    ///
    /// # Errors
    /// `E::custom`, at the first key written more than once, outside `parse_document`.
    pub(crate) fn from_written<E: de::Error>(
        mut written: Vec<Member>,
        place: Place,
    ) -> Result<Self, E> {
        if written.is_empty() {
            return Ok(Self(None));
        }
        let ascending = written.windows(2).all(|pair| pair[0].0 < pair[1].0);
        if !ascending {
            written.sort_by(|a, b| a.0.cmp(&b.0));
            // The members of one key are neighbours once sorted: each run longer than one is a
            // key written more than once.
            let mut run = 0;
            for end in 1..=written.len() {
                if written
                    .get(end)
                    .is_some_and(|member| member.0 == written[run].0)
                {
                    continue;
                }
                if end - run > 1 {
                    repeated_members::found::<E>(place, &written[run].0, end - run)?;
                }
                run = end;
            }
            written.dedup_by(|later, earlier| later.0 == earlier.0);
        }
        written.shrink_to_fit();
        Ok(Self(Some(Box::new(written))))
    }

    /// The members `pairs`, each key once: what a test builds where a read would. Panics when a
    /// key is given twice.
    #[cfg(test)]
    pub(crate) fn of_distinct(pairs: impl IntoIterator<Item = (String, JsonText)>) -> Self {
        let written = pairs
            .into_iter()
            .map(|(key, value)| (key.into_boxed_str(), value))
            .collect();
        Self::from_written::<serde::de::value::Error>(written, Place::Nested)
            .expect("each key is given once")
    }

    /// Keep only the members whose key `keep` holds to; a list left empty is released.
    pub(crate) fn retain_keys(&mut self, mut keep: impl FnMut(&str) -> bool) {
        if let Some(members) = self.0.as_mut() {
            members.retain(|(key, _)| keep(key));
            if members.is_empty() {
                self.0 = None;
            } else {
                members.shrink_to_fit();
            }
        }
    }

    /// The members as a slice, in key order.
    fn as_slice(&self) -> &[Member] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }

    /// Where `key` is (`Ok`) or would be inserted (`Err`).
    fn position(&self, key: &str) -> Result<usize, usize> {
        self.as_slice()
            .binary_search_by(|(held, _)| (**held).cmp(key))
    }

    /// Whether there are no members.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// The number of members.
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// Whether `key` is a member's key, compared byte for byte.
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_ok()
    }

    /// The value of `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&JsonText> {
        let index = self.position(key).ok()?;
        self.as_slice().get(index).map(|(_, value)| value)
    }

    /// The keys, in order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.as_slice().iter().map(|(key, _)| &**key)
    }

    /// The members, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &JsonText)> {
        self.as_slice().iter().map(|(key, value)| (&**key, value))
    }

    /// Set `key` to `value`, returning the value it replaces. Linear in the number of members
    /// (the list is kept sorted): read many members as an object ([`Deserialize`]) instead.
    pub fn insert(&mut self, key: &str, value: JsonText) -> Option<JsonText> {
        match self.position(key) {
            Ok(index) => self
                .0
                .as_mut()
                .and_then(|members| members.get_mut(index))
                .map(|(_, held)| std::mem::replace(held, value)),
            Err(index) => {
                self.0
                    .get_or_insert_with(Box::default)
                    .insert(index, (key.into(), value));
                None
            }
        }
    }

    /// Remove `key`, returning its value. A list left empty is released.
    pub fn remove(&mut self, key: &str) -> Option<JsonText> {
        let index = self.position(key).ok()?;
        let members = self.0.as_mut()?;
        let (_, value) = members.remove(index);
        if members.is_empty() {
            self.0 = None;
        }
        Some(value)
    }

    /// The members as the text of one JSON object.
    #[must_use]
    pub fn to_object(&self) -> JsonText {
        let written = text_of::<serde::de::value::Error>(|out| {
            out.push(b'{');
            for (index, (key, value)) in self.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_scalar(out, key)?;
                out.push(b':');
                out.extend_from_slice(value.as_str().as_bytes());
            }
            out.push(b'}');
            Ok(())
        });
        // Writing keys to memory cannot fail; `null` is what a failed write would leave.
        written.unwrap_or_else(|_| JsonText::null())
    }
}

impl fmt::Debug for JsonMembers {
    /// A map of each key to its parsed value's `Debug`, as the field printed when it was a
    /// `BTreeMap<String, serde_json::Value>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl Serialize for JsonMembers {
    /// A map of each key to its value, in key order; flattened into its holder by the DTO.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (key, value) in self.iter() {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for JsonMembers {
    /// Reads a JSON object as its members. An object that writes a key twice, at its top or in
    /// any value, is refused.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MembersVisitor)
    }
}

/// A JSON object read as its members.
struct MembersVisitor;

impl<'de> Visitor<'de> for MembersVisitor {
    type Value = JsonMembers;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<JsonMembers, A::Error> {
        let mut written = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            written.push((key.into_boxed_str(), map.next_value::<JsonText>()?));
        }
        JsonMembers::from_written(written, Place::Nested)
    }
}

#[cfg(test)]
#[path = "json_members_tests.rs"]
mod tests;
