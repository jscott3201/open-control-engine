//! Forward canonical extension tokens to the DTO serializer, without rebuilding
//! a `Value` tree. The JSON reader owns token boundaries, escaping and depth.
//! In particular, a dense array of small objects costs no map per element.
use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde::ser::{Error as _, Serialize, SerializeMap, SerializeSeq, Serializer};
use std::{cell::Cell, fmt};

pub(super) fn stream<S: Serializer>(text: &str, out: S) -> Result<S::Ok, S::Error> {
    let mut input = serde_json::Deserializer::from_str(text);
    let written = input
        .deserialize_any(Write(out))
        .map_err(S::Error::custom)?;
    input.end().map_err(S::Error::custom)?;
    Ok(written)
}

// A sequence/map accepts a borrowed Serialize, while the reader hands each
// element to its seed by value. Consume that element once, synchronously.
struct Element<D>(Cell<Option<D>>);

impl<'de, D: Deserializer<'de>> Serialize for Element<D> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let input = self
            .0
            .take()
            .ok_or_else(|| S::Error::custom("repeated JSON element"))?;
        input.deserialize_any(Write(out)).map_err(S::Error::custom)
    }
}

struct Item<'a, T>(&'a mut T);
impl<'de, T: SerializeSeq> DeserializeSeed<'de> for Item<'_, T> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        self.0
            .serialize_element(&Element(Cell::new(Some(input))))
            .map_err(D::Error::custom)
    }
}

struct Member<'a, T>(&'a mut T, bool);
impl<'de, T: SerializeMap> DeserializeSeed<'de> for Member<'_, T> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        let element = Element(Cell::new(Some(input)));
        if self.1 {
            self.0.serialize_key(&element)
        } else {
            self.0.serialize_value(&element)
        }
        .map_err(D::Error::custom)
    }
}

struct Write<S>(S);
impl<'de, S: Serializer> Visitor<'de> for Write<S> {
    type Value = S::Ok;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut input: A) -> Result<S::Ok, A::Error> {
        let mut out = self
            .0
            .serialize_seq(input.size_hint())
            .map_err(A::Error::custom)?;
        while input.next_element_seed(Item(&mut out))?.is_some() {}
        out.end().map_err(A::Error::custom)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut input: A) -> Result<S::Ok, A::Error> {
        let mut out = self
            .0
            .serialize_map(input.size_hint())
            .map_err(A::Error::custom)?;
        while input.next_key_seed(Member(&mut out, true))?.is_some() {
            input.next_value_seed(Member(&mut out, false))?;
        }
        out.end().map_err(A::Error::custom)
    }
    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<S::Ok, E> {
        self.0.serialize_str(v).map_err(E::custom)
    }
    fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<S::Ok, E> {
        self.0.serialize_bool(v).map_err(E::custom)
    }
    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<S::Ok, E> {
        self.0.serialize_i64(v).map_err(E::custom)
    }
    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<S::Ok, E> {
        self.0.serialize_u64(v).map_err(E::custom)
    }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<S::Ok, E> {
        self.0.serialize_f64(v).map_err(E::custom)
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<S::Ok, E> {
        self.0.serialize_unit().map_err(E::custom)
    }
}
