//! How the Layer-A DTO is read: each value built once, straight from the document (issue #847).
//!
//! serde's derive reads an untagged enum ([`CxfValue`], [`TermAttr`], [`crate::Context`] and the
//! helper [`OneOrMany`] used) by first buffering the whole value as serde's private `Content` tree
//! and then trying each variant against that copy, and a struct with a flattened map
//! ([`crate::Node`], [`crate::IriRef`], [`crate::CxfDocument`]) by buffering every key it does not
//! model the same way until the struct is finished. A list of zeros in `S231:value` was held as `Content` (32 bytes an element)
//! and then rebuilt as a `Vec<CxfValue>` (72), both grown by doubling: 256 bytes an element of two
//! bytes of document. Nested maps in a node's pass-through keys were held as `Content` (256 bytes
//! a map) beside the `serde_json::Value` built from it (632).
//!
//! The impls here and in [`crate::dto_read_objects`] read every token once and build what the derived impls built: the same variant
//! for every input, the same values, and a refusal for every input the derived impls refused. A
//! list is shrunk to its length once read, so it holds no spare room. Two things differ, and only
//! for a document that is refused: the line and column of a parse error can name a point inside
//! the value instead of its end, and a malformed element of a `OneOrMany` (a reference, a label
//! or a type) is refused with the element's own message instead of "data did not match any
//! variant of untagged enum Helper". The derived types they replace are kept as the oracle of the
//! equivalence tests (`dto_read_tests.rs`).

use std::fmt;
use std::marker::PhantomData;

use serde::de::value::{BorrowedStrDeserializer, MapAccessDeserializer, StrDeserializer};
use serde::de::{
    self, Deserialize, DeserializeSeed, Deserializer, IgnoredAny, IntoDeserializer, MapAccess,
    SeqAccess, Visitor,
};

use crate::dto::{CxfValue, OneOrMany, TermAttr, TypedLiteral};
use crate::json_members::JsonMembers;
use crate::json_text::JsonText;
use crate::json_text_read::{text_of, write_scalar, write_seq};
use crate::repeated_members::Place;

/// The message serde's untagged derive gave a [`CxfValue`] that matched no variant, kept word for
/// word: a value the derive refused is refused with the same text.
const NO_CXF_VALUE: &str = "data did not match any variant of untagged enum CxfValue";

/// A map key read as the index of one of `names`, or as the key itself when it is none of them. A
/// key that names a field is never copied.
pub(crate) struct Key {
    /// The names a key is matched against, exactly as written in the document after unescaping.
    pub(crate) names: &'static [&'static str],
}

/// What [`Key`] read.
pub(crate) enum Field {
    /// The index of the name in [`Key::names`].
    Named(usize),
    /// A key that is none of the names, as written (after JSON unescaping).
    Other(String),
}

impl<'de> DeserializeSeed<'de> for Key {
    type Value = Field;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Field, D::Error> {
        deserializer.deserialize_identifier(self)
    }
}

impl<'de> Visitor<'de> for Key {
    type Value = Field;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a key")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<Field, E> {
        Ok(match self.names.iter().position(|name| *name == key) {
            Some(index) => Field::Named(index),
            None => Field::Other(key.to_owned()),
        })
    }

    fn visit_string<E: de::Error>(self, key: String) -> Result<Field, E> {
        Ok(match self.names.iter().position(|name| *name == key) {
            Some(index) => Field::Named(index),
            None => Field::Other(key),
        })
    }
}

/// A value read as `Some` string, or `None` when it is anything else, which is read past.
struct Text;

impl<'de> DeserializeSeed<'de> for Text {
    type Value = Option<String>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Text {
    type Value = Option<String>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
        Ok(Some(text.to_owned()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Self::Value, E> {
        Ok(Some(text))
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(None)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(None)
    }
}

/// One of a typed literal's two string members as the derive read it: present exactly once and a
/// string, or not usable (absent, written twice, or not a string).
#[derive(Default)]
enum Member {
    /// Not written.
    #[default]
    Absent,
    /// Written once, as this string.
    Once(String),
    /// Written twice or more, or once as something other than a string.
    Unusable,
}

impl Member {
    /// Record one more occurrence: `text` is `Some` when it was a string.
    fn see(&mut self, text: Option<String>) {
        *self = match (std::mem::take(self), text) {
            (Member::Absent, Some(text)) => Member::Once(text),
            _ => Member::Unusable,
        };
    }

    /// The string when it was written exactly once as one.
    fn once(self) -> Option<String> {
        match self {
            Member::Once(text) => Some(text),
            Member::Absent | Member::Unusable => None,
        }
    }
}

/// Build `values` into a list that holds no spare room.
pub(crate) fn exact<T>(mut values: Vec<T>) -> Vec<T> {
    values.shrink_to_fit();
    values
}

impl<'de> Deserialize<'de> for CxfValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(CxfValueVisitor)
    }
}

/// The untagged arms of [`CxfValue`] in their order: a boolean, an integer that fits `i64`, any
/// other number, a typed literal, a list, a string.
struct CxfValueVisitor;

impl<'de> Visitor<'de> for CxfValueVisitor {
    type Value = CxfValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(NO_CXF_VALUE)
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<CxfValue, E> {
        Ok(CxfValue::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<CxfValue, E> {
        Ok(CxfValue::Int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<CxfValue, E> {
        // Keep the derive's provisional representation. `integer_tokens` checks the source
        // spelling after structural refusals, including overflow already delivered as f64.
        Ok(i64::try_from(value).map_or(CxfValue::Float(value as f64), CxfValue::Int))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<CxfValue, E> {
        Ok(CxfValue::Float(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<CxfValue, E> {
        Ok(CxfValue::Expr(value.to_owned()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<CxfValue, E> {
        Ok(CxfValue::Expr(value))
    }

    fn visit_unit<E: de::Error>(self) -> Result<CxfValue, E> {
        Err(E::custom(NO_CXF_VALUE))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<CxfValue, A::Error> {
        let mut elements = Vec::new();
        while let Some(element) = seq.next_element::<CxfValue>()? {
            elements.push(element);
        }
        Ok(CxfValue::List(exact(elements)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<CxfValue, A::Error> {
        // The `Typed` arm: `@value` and `@type` each exactly once and a string; every other key
        // kept in `extra`, a repeated one refused. Any other object matched no arm.
        let (mut value, mut datatype) = (Member::Absent, Member::Absent);
        let mut extra = Vec::new();
        while let Some(key) = map.next_key_seed(Key {
            names: &["@value", "@type"],
        })? {
            match key {
                Field::Named(0) => value.see(map.next_value_seed(Text)?),
                Field::Named(_) => datatype.see(map.next_value_seed(Text)?),
                Field::Other(key) => {
                    extra.push((key.into_boxed_str(), map.next_value::<JsonText>()?));
                }
            }
        }
        match (value.once(), datatype.once()) {
            (Some(value), Some(datatype)) => Ok(CxfValue::Typed(Box::new(TypedLiteral {
                value,
                datatype,
                extra: JsonMembers::from_written(extra, Place::Nested)?,
            }))),
            _ => Err(de::Error::custom(NO_CXF_VALUE)),
        }
    }
}

impl<'de> Deserialize<'de> for TermAttr {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(TermAttrVisitor)
    }
}

/// The untagged arms of [`TermAttr`] in their order: a string, a typed literal, an IRI node, and
/// any other JSON value.
struct TermAttrVisitor;

impl<'de> Visitor<'de> for TermAttrVisitor {
    type Value = TermAttr;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_str<E: de::Error>(self, term: &str) -> Result<TermAttr, E> {
        Ok(TermAttr::Bare(term.to_owned()))
    }

    fn visit_string<E: de::Error>(self, term: String) -> Result<TermAttr, E> {
        Ok(TermAttr::Bare(term))
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<TermAttr, E> {
        text_of(|out| write_scalar(out, &value)).map(TermAttr::Other)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<TermAttr, E> {
        text_of(|out| write_scalar(out, &value)).map(TermAttr::Other)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<TermAttr, E> {
        text_of(|out| write_scalar(out, &value)).map(TermAttr::Other)
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<TermAttr, E> {
        text_of(|out| write_scalar(out, &value)).map(TermAttr::Other)
    }

    fn visit_unit<E: de::Error>(self) -> Result<TermAttr, E> {
        Ok(TermAttr::Other(JsonText::null()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<TermAttr, A::Error> {
        text_of(|out| write_seq(out, seq)).map(TermAttr::Other)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<TermAttr, A::Error> {
        // Every key is held once, as each arm held its keys, and a repeated one is refused; the
        // arm is chosen when the object ends. A typed literal or IRI node whose member is no
        // string matched the next arm.
        let mut written_members = Vec::new();
        let mut written = [0_u8; 3];
        while let Some(key) = map.next_key::<String>()? {
            if let Some(index) = ["@value", "@type", "@id"].iter().position(|k| *k == key) {
                written[index] = written[index].saturating_add(1);
            }
            written_members.push((key.into_boxed_str(), map.next_value::<JsonText>()?));
        }
        let mut entries = JsonMembers::from_written(written_members, Place::Nested)?;
        let once = |entries: &JsonMembers, index: usize, key: &str| {
            written[index] == 1 && entries.get(key).is_some_and(JsonText::is_string)
        };
        if once(&entries, 0, "@value") && once(&entries, 1, "@type") {
            let value = take_string(&mut entries, "@value");
            let datatype = take_string(&mut entries, "@type");
            return Ok(TermAttr::Typed {
                value,
                datatype,
                extra: entries,
            });
        }
        if once(&entries, 2, "@id") {
            let id = take_string(&mut entries, "@id");
            return Ok(TermAttr::Iri { id, extra: entries });
        }
        // The members in key order, as the derived impl's `serde_json::Map`, a `BTreeMap` in
        // this build, held them.
        Ok(TermAttr::Other(entries.to_object()))
    }
}

/// Remove `key`, which holds a string, from `entries` and return the string. Members left empty
/// hold no allocation, so a term read as a typed literal or an IRI node with no other key keeps
/// nothing for its other keys.
fn take_string(entries: &mut JsonMembers, key: &str) -> String {
    entries
        .remove(key)
        .and_then(|text| text.as_string())
        // The caller checked the member is a string.
        .unwrap_or_default()
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for OneOrMany<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(OneOrManyVisitor(PhantomData))
    }
}

/// A list is [`OneOrMany::Many`]; any other value is [`OneOrMany::One`], read as `T`.
struct OneOrManyVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for OneOrManyVisitor<T> {
    type Value = OneOrMany<T>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a value or a list of values")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = seq.next_element::<T>()? {
            values.push(value);
        }
        Ok(OneOrMany::Many(exact(values)))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        T::deserialize(MapAccessDeserializer::new(map)).map(OneOrMany::One)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        T::deserialize(StrDeserializer::<E>::new(value)).map(OneOrMany::One)
    }

    fn visit_borrowed_str<E: de::Error>(self, value: &'de str) -> Result<Self::Value, E> {
        T::deserialize(BorrowedStrDeserializer::<E>::new(value)).map(OneOrMany::One)
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        T::deserialize(value.into_deserializer()).map(OneOrMany::One)
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
        T::deserialize(value.into_deserializer()).map(OneOrMany::One)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        T::deserialize(value.into_deserializer()).map(OneOrMany::One)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        T::deserialize(value.into_deserializer()).map(OneOrMany::One)
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        T::deserialize(value.into_deserializer()).map(OneOrMany::One)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        T::deserialize(().into_deserializer()).map(OneOrMany::One)
    }
}

#[cfg(test)]
#[path = "dto_read_tests.rs"]
mod tests;
