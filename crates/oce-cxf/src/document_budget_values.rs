//! The counts inside a node's values (issue #847): the elements of the lists the DTO models and
//! the values it holds as plain JSON. The parent module has the budgets and the order with the
//! parse; every visit here reads a value as the parse reads it or skips it by its syntax alone.

use std::fmt;

use serde::Deserializer;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};

use super::{Budget, Tally};

/// A key compared with `names` as raw bytes, after JSON unescaping, as the parse reads it: the
/// index of the name it is, if any. Neither UTF-8 nor a `\u` escape's code point is checked.
pub(super) struct KeyAmong(pub(super) &'static [&'static [u8]]);

impl<'de> DeserializeSeed<'de> for KeyAmong {
    type Value = Option<usize>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_bytes(self)
    }
}

impl<'de> Visitor<'de> for KeyAmong {
    type Value = Option<usize>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a key")
    }

    fn visit_bytes<E: de::Error>(self, key: &[u8]) -> Result<Self::Value, E> {
        Ok(self.0.iter().position(|name| *name == key))
    }
}

/// A value held as plain JSON: counted as one value before it is read, then every value inside
/// it.
pub(super) struct Held<'t>(pub(super) &'t Tally);

impl<'de> DeserializeSeed<'de> for Held<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        self.0.count(Budget::JsonValues, 1)?;
        deserializer.deserialize_any(Inside(self.0))
    }
}

/// The values inside a value held as plain JSON, not the value itself: each element of a list and
/// the value of each member of an object, each as a [`Held`] value.
pub(super) struct Inside<'t>(pub(super) &'t Tally);

impl<'de> DeserializeSeed<'de> for Inside<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Inside<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    scalars_read_past!();

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(Held(self.0))?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_key_seed(KeyAmong(&[]))?.is_some() {
            map.next_value_seed(Held(self.0))?;
        }
        Ok(())
    }
}

/// An element of a modeled list: counted before it is read, then read by `then`.
struct Element<'t, S> {
    tally: &'t Tally,
    then: S,
}

impl<'de, S: DeserializeSeed<'de, Value = ()>> DeserializeSeed<'de> for Element<'_, S> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        self.tally.count(Budget::ListElements, 1)?;
        self.then.deserialize(deserializer)
    }
}

/// A value read past by its syntax alone.
struct Skipped;

impl<'de> DeserializeSeed<'de> for Skipped {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_ignored_any(IgnoredAny).map(drop)
    }
}

/// `@type` or `S231:label`: the elements of a list counted and each read past (the DTO holds
/// strings, and the parse refuses anything else); one value read past.
pub(super) struct Strings<'t>(pub(super) &'t Tally);

impl<'de> DeserializeSeed<'de> for Strings<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Strings<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a string or a list of strings")
    }

    scalars_read_past!();

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let element = || Element {
            tally: self.0,
            then: Skipped,
        };
        while seq.next_element_seed(element())?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(())
    }
}

/// An edge: the elements of a list counted and each read as a reference; one reference.
pub(super) struct Edges<'t>(pub(super) &'t Tally);

impl<'de> DeserializeSeed<'de> for Edges<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Edges<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a reference or a list of references")
    }

    scalars_read_past!();

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let element = || Element {
            tally: self.0,
            then: ReferenceCount(self.0),
        };
        while seq.next_element_seed(element())?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<(), A::Error> {
        ReferenceCount(self.0).visit_map(map)
    }
}

/// A reference object: every member beside `@id` held as plain JSON. A value of no reference's
/// shape is read past: the parse refuses it.
pub(super) struct ReferenceCount<'t>(pub(super) &'t Tally);

impl<'de> DeserializeSeed<'de> for ReferenceCount<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ReferenceCount<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a reference")
    }

    scalars_and_lists_read_past!();

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key_seed(KeyAmong(&[b"@id"]))? {
            match name {
                Some(_) => map.next_value_seed(Skipped)?,
                None => map.next_value_seed(Held(self.0))?,
            }
        }
        Ok(())
    }
}

/// `S231:value`, `min`, `max` or `nominal`: the elements of a list counted and each read as a
/// value in turn, so that a nested list counts too; a typed literal's members beside `@value` and
/// `@type` held as plain JSON.
pub(super) struct LiteralCount<'t>(pub(super) &'t Tally);

impl<'de> DeserializeSeed<'de> for LiteralCount<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for LiteralCount<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a CXF value")
    }

    scalars_read_past!();

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let element = || Element {
            tally: self.0,
            then: LiteralCount(self.0),
        };
        while seq.next_element_seed(element())?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key_seed(KeyAmong(&[b"@value", b"@type"]))? {
            match name {
                Some(_) => map.next_value_seed(Skipped)?,
                None => map.next_value_seed(Held(self.0))?,
            }
        }
        Ok(())
    }
}

/// `S231:unit`, `quantity` or `displayUnit`. A string is the term and holds nothing as plain JSON.
/// An object is a typed literal when it writes `@value` and `@type` each once and as a string, or
/// else an IRI node when it writes `@id` once and as a string; its other members are held as plain
/// JSON. Any other term (another object, a list, a number, a boolean) is held whole: itself and
/// every value inside it.
pub(super) struct TermCount<'t>(pub(super) &'t Tally);

impl<'de> DeserializeSeed<'de> for TermCount<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for TermCount<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a term")
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<(), E> {
        self.0.count(Budget::JsonValues, 1)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<(), E> {
        self.0.count(Budget::JsonValues, 1)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<(), E> {
        self.0.count(Budget::JsonValues, 1)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<(), E> {
        self.0.count(Budget::JsonValues, 1)
    }

    // `null` is an absent term.
    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<(), A::Error> {
        self.0.count(Budget::JsonValues, 1)?;
        Inside(self.0).visit_seq(seq)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        // `@value`, `@type` and `@id`: how often each is written, and whether its last is a
        // string. A string one is counted when the object ends, once the arm that takes it is
        // known; any other is held whatever the arm and is counted as it is read.
        let mut written = [0_usize; 3];
        let mut string = [false; 3];
        let mut deferred: usize = 0;
        while let Some(name) = map.next_key_seed(KeyAmong(&[b"@value", b"@type", b"@id"]))? {
            match name {
                Some(index) => {
                    written[index] = written[index].saturating_add(1);
                    string[index] = map.next_value_seed(StringOrHeld(self.0))?;
                    if string[index] {
                        deferred = deferred.saturating_add(1);
                    }
                }
                None => map.next_value_seed(Held(self.0))?,
            }
        }
        let once = |index: usize| written[index] == 1 && string[index];
        let held = if once(0) && once(1) {
            deferred - 2
        } else if once(2) {
            deferred - 1
        } else {
            // No modeled shape: the object itself is held too.
            deferred.saturating_add(1)
        };
        self.0.count(Budget::JsonValues, held)
    }
}

/// A member of a term object that may be one the term models: `true` when it is a string, which
/// is counted by the caller; otherwise held as plain JSON and counted here.
struct StringOrHeld<'t>(&'t Tally);

impl<'de> DeserializeSeed<'de> for StringOrHeld<'_> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for StringOrHeld<'_> {
    type Value = bool;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<bool, E> {
        Ok(true)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<bool, E> {
        self.0.count(Budget::JsonValues, 1).map(|()| false)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<bool, E> {
        self.0.count(Budget::JsonValues, 1).map(|()| false)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<bool, E> {
        self.0.count(Budget::JsonValues, 1).map(|()| false)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<bool, E> {
        self.0.count(Budget::JsonValues, 1).map(|()| false)
    }

    fn visit_unit<E: de::Error>(self) -> Result<bool, E> {
        self.0.count(Budget::JsonValues, 1).map(|()| false)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<bool, A::Error> {
        self.0.count(Budget::JsonValues, 1)?;
        Inside(self.0).visit_seq(seq).map(|()| false)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<bool, A::Error> {
        self.0.count(Budget::JsonValues, 1)?;
        Inside(self.0).visit_map(map).map(|()| false)
    }
}
