//! A JSON value the reader does not model, held as its canonical text (issue #875).
//!
//! The DTO keeps every value no field models so a document round-trips (R-8): the value of a key a
//! node, a reference, a typed literal, a term or the document does not model, a term of no
//! modeled shape, and the members of the `@context`. Held as a `serde_json::Value`, each
//! non-empty object among them was a map node of 632 bytes whatever it wrote, 41 MB at
//! [`crate::MAX_DOCUMENT_JSON_VALUES`]. A [`JsonText`] holds the value as the text
//! `serde_json` writes for it, one allocation of the text's length.
//!
//! **Canonical text.** The text is exactly what `serde_json::to_string` gives for the
//! `serde_json::Value` the same input reads as: no whitespace, an object's members sorted by key,
//! numbers and strings in `serde_json`'s spelling. An object that writes a key twice, which the
//! `Value` holds as its last value, is refused instead (issues #898 and #899). So a
//! document writes the bytes it wrote when the value was held parsed, two values are equal when
//! their texts are, and reading the text gives the value back. The reader builds the text token
//! by token ([`crate::json_text_read`]) and never builds the parsed value.

use std::fmt;

use serde::{Serialize, Serializer};

use crate::json_members::JsonMembers;

/// One JSON value as canonical text.
///
/// The text is exactly what `serde_json::to_string` gives for the `serde_json::Value` the same
/// input reads as: no whitespace, an object's members sorted by key, numbers and strings in
/// `serde_json`'s spelling; an input whose object writes a key twice is refused, where the
/// `Value` holds the last value (issues #898 and #899). Two values are equal when their
/// texts are, so a type that holds one and derives equality ([`crate::TypedLiteral`],
/// [`crate::TermAttr`], [`crate::IriRef`]) compares text: `-0.0` and `0.0` differ, as do `1.0`
/// and `1`.
///
/// "What `serde_json::to_string` gives for the `Value`" holds for `serde_json`'s default map
/// and number representation, which is what this workspace builds. Cargo unifies features, so a
/// host build that turns on `serde_json`'s `preserve_order` changes what a `Value` writes while
/// this text stays sorted by key. One that turns on `arbitrary_precision` breaks the reader:
/// `serde_json` then hands every number to a visitor as a one-member map under a private key,
/// which this type's reader, like the DTO's other hand-written readers, takes for an object
/// and writes as one. This crate is neither built nor tested with that feature.
///
/// A value of this type parses when it was built by the reader from JSON text `serde_json`
/// accepted, from a `serde_json::Value` that was checked ([`JsonText::from_value`]), or from a
/// string ([`JsonText::string`]). One deserialized from another format (for example from a
/// `serde_json::Value` in memory, which has no nesting limit) may nest deeper than `serde_json`
/// reads: [`JsonText::to_value`] and writing it then return the `serde_json` error, never a
/// panic.
#[derive(Clone, PartialEq, Eq)]
pub struct JsonText(Box<str>);

impl JsonText {
    /// The value `null`.
    #[must_use]
    pub fn null() -> Self {
        Self("null".into())
    }

    /// The JSON string that holds `text`.
    #[must_use]
    pub fn string(text: &str) -> Self {
        let mut out = Vec::with_capacity(text.len() + 2);
        // Writing a string to memory cannot fail; `null` is what a failed write would leave.
        match serde_json::to_writer(&mut out, text).map(|()| String::from_utf8(out)) {
            Ok(Ok(written)) => Self(written.into_boxed_str()),
            _ => Self::null(),
        }
    }

    /// The canonical text of `value`.
    ///
    /// # Errors
    /// The `serde_json` error when `value` nests deeper than `serde_json` reads (127 levels): a
    /// text that could not be read back is never held.
    pub fn from_value(value: &serde_json::Value) -> Result<Self, serde_json::Error> {
        // Read as the reader reads a document: the nesting limit is the one check a value can
        // fail, and the text read back is the text written.
        serde_json::from_str(&serde_json::to_string(value)?)
    }

    /// Canonical text the reader wrote: the caller holds that `text` is canonical.
    pub(crate) fn from_canonical(text: String) -> Self {
        Self(text.into_boxed_str())
    }

    /// The text: compact JSON, as `serde_json` writes the value.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The value parsed. A non-empty object in it costs a map node of 632 bytes, which is what
    /// holding the text avoids: read a member with [`JsonText::members`] or a string with
    /// [`JsonText::as_string`] where that is all that is needed.
    ///
    /// # Errors
    /// None for a text this type holds; the `serde_json` error otherwise.
    pub fn to_value(&self) -> Result<serde_json::Value, serde_json::Error> {
        serde_json::from_str(&self.0)
    }

    /// Whether the value is a JSON string.
    #[must_use]
    pub fn is_string(&self) -> bool {
        self.0.starts_with('"')
    }

    /// Whether the value is a JSON object.
    #[must_use]
    pub fn is_object(&self) -> bool {
        self.0.starts_with('{')
    }

    /// The string, when the value is one.
    #[must_use]
    pub fn as_string(&self) -> Option<String> {
        if self.is_string() {
            serde_json::from_str(&self.0).ok()
        } else {
            None
        }
    }

    /// The members of the object, when the value is one, each value as its own text.
    #[must_use]
    pub fn members(&self) -> Option<JsonMembers> {
        if self.is_object() {
            serde_json::from_str(&self.0).ok()
        } else {
            None
        }
    }
}

impl fmt::Display for JsonText {
    /// The text itself, which is how `serde_json::Value` displays the same value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for JsonText {
    /// The parsed value's `Debug`, as the field printed when it held a `serde_json::Value`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.to_value() {
            Ok(value) => fmt::Debug::fmt(&value, f),
            Err(_) => f.write_str(&self.0),
        }
    }
}

#[path = "json_text_write.rs"]
mod write;

thread_local! {
    // Only the private compact sizing pass supplies a counter. Serde's
    // derived field walk reaches JsonText at every nesting site.
    static EXTRA_BYTES: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Count each extension as a single digit plus the remaining canonical bytes.
/// The placeholder is never emitted to a caller. No token, including an
/// escaped object key, needs to be decoded until the entire document fits.
pub(crate) fn measure_document(doc: &crate::CxfDocument) -> Result<usize, crate::CxfError> {
    struct Restore(Option<usize>);
    impl Drop for Restore {
        fn drop(&mut self) {
            EXTRA_BYTES.set(self.0);
        }
    }
    let _restore = Restore(EXTRA_BYTES.replace(Some(0)));
    crate::semantic::ByteCount::measure(true, |sink| {
        serde_json::to_writer(&mut *sink, doc)?;
        sink.charge(EXTRA_BYTES.get().unwrap_or_default());
        Ok(())
    })
}

impl Serialize for JsonText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(extra) = EXTRA_BYTES.get() {
            EXTRA_BYTES.set(Some(extra.saturating_add(self.0.len() - 1)));
            return serializer.serialize_u8(0);
        }
        write::stream(&self.0, serializer)
    }
}

#[cfg(test)]
#[path = "json_text_tests.rs"]
pub(crate) mod tests;
