//! The keys of a JSON object that no field models, each with its value as text (issue #875).
//!
//! A [`JsonMembers`] stands where the DTO held a `BTreeMap<String, serde_json::Value>`: on the
//! document, a node, a reference, a typed literal and a term, and as the `@context` map. Such a
//! map cost its holder 24 bytes when empty, which is nearly always, and a map node of 632 bytes
//! for its first key. This one is a pointer, 8 bytes, that is null when there are no members, and
//! a list of 32 bytes a member otherwise: a key and a [`JsonText`].
//!
//! It reads as the map did: members in key order (byte order of the key, as `String` orders),
//! one member a key, the last written winning.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::json_text::JsonText;
use crate::json_text_read::{text_of, write_scalar};

/// One member: its key and its value's text.
pub(crate) type Member = (Box<str>, JsonText);

/// The members of a JSON object that no field models, each value held as its [`JsonText`].
///
/// It reads as a `BTreeMap<String, serde_json::Value>` did: members in key order (byte order of
/// the key), one member a key, the last written winning. It is one pointer, null when there are
/// no members, and a list of 32 bytes a member otherwise.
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

    /// The members of `written`, in the order written: sorted by key, the last of a repeated key
    /// kept, held with no spare room.
    pub(crate) fn from_written(mut written: Vec<Member>) -> Self {
        if written.is_empty() {
            return Self(None);
        }
        let ascending = written.windows(2).all(|pair| pair[0].0 < pair[1].0);
        if !ascending {
            // Stable, so the members of one key stay in the order written.
            written.sort_by(|a, b| a.0.cmp(&b.0));
            // `dedup_by` drops the later of two equal neighbours: swap first, so the later
            // member's value is the one kept.
            written.dedup_by(|later, earlier| {
                let repeated = later.0 == earlier.0;
                if repeated {
                    std::mem::swap(later, earlier);
                }
                repeated
            });
        }
        written.shrink_to_fit();
        Self(Some(Box::new(written)))
    }

    /// The members themselves, in key order, leaving none: what [`JsonMembers::from_written`]
    /// takes back.
    pub(crate) fn take_written(&mut self) -> Vec<Member> {
        self.0.take().map_or_else(Vec::new, |members| *members)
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
    /// (the list is kept sorted): collect many members with [`FromIterator`] instead.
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

impl FromIterator<(String, JsonText)> for JsonMembers {
    /// The members in the order given, the last of a repeated key kept.
    fn from_iter<I: IntoIterator<Item = (String, JsonText)>>(members: I) -> Self {
        Self::from_written(
            members
                .into_iter()
                .map(|(key, value)| (key.into_boxed_str(), value))
                .collect(),
        )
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
        Ok(JsonMembers::from_written(written))
    }
}

#[cfg(test)]
#[path = "json_members_tests.rs"]
mod tests;
