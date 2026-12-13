//! Recover integer spellings that `deserialize_any` can hand the DTO as floats (#719).
//!
//! Only negative zero and magnitudes at least 2^63 are ambiguous (including the rounded first
//! integer below i64::MIN). On that slow path walk the already accepted bytes alongside the DTO,
//! taking token boundaries from serde_json. No second tree, token list or copy of the document.
//! The walk is linear, with one key at a time and recursion only over parsed, depth-limited
//! literal lists. Objects inside a literal are typed literals: never inspect their metadata.
//! As in `authored_nodes`, avoid serde_json features that change unrelated JSON readers.

use oce_diag::{DiagCode, Diagnostic};
use serde::de::{DeserializeOwned, IgnoredAny};

use crate::{CxfDocument, CxfValue, Node};

fn ambiguous(value: &CxfValue) -> bool {
    match value {
        CxfValue::Float(v) => {
            v.to_bits() == (-0.0_f64).to_bits() || v.abs() >= 9_223_372_036_854_775_808.0
        }
        CxfValue::List(items) => items.iter().any(ambiguous),
        _ => false,
    }
}

/// Check after shape and repeated-key refusals. `term` maps a written key to its modeled term:
/// compact keys at parse, also expanded spellings after successful property normalization.
pub(crate) fn check(
    doc: &mut CxfDocument,
    bytes: &[u8],
    term: impl Fn(&str) -> Option<&str>,
) -> Result<(), Diagnostic> {
    if !doc.graph.iter().any(|node| {
        [&node.value, &node.min, &node.max, &node.nominal]
            .into_iter()
            .any(|field| field.as_deref().is_some_and(ambiguous))
    }) {
        return Ok(());
    }
    let mut cursor = Cursor(bytes);
    cursor.expect(b'{')?;
    while let Some(key) = cursor.key()? {
        if key == "@graph" {
            cursor.expect(b'[')?;
            for node in &mut doc.graph {
                cursor.node(node, &term)?;
            }
            return cursor.expect(b']');
        }
        cursor.take::<IgnoredAny>()?;
    }
    Err(mismatch())
}

fn mismatch() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "could not re-read CXF literal tokens",
    )
}

/// A suffix of the original JSON. Separators and whitespace have already been validated.
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn skip(&mut self) {
        while let Some((b' ' | b'\t' | b'\n' | b'\r' | b',', rest)) = self.0.split_first() {
            self.0 = rest;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), Diagnostic> {
        self.skip();
        self.0 = self.0.strip_prefix(&[byte]).ok_or_else(mismatch)?;
        Ok(())
    }

    fn take<T: DeserializeOwned>(&mut self) -> Result<(T, &'a [u8]), Diagnostic> {
        self.skip();
        let mut stream = serde_json::Deserializer::from_slice(self.0).into_iter::<T>();
        let value = stream.next().and_then(Result::ok).ok_or_else(mismatch)?;
        let (token, rest) = self.0.split_at(stream.byte_offset());
        self.0 = rest;
        Ok((value, token))
    }

    fn key(&mut self) -> Result<Option<String>, Diagnostic> {
        self.skip();
        if let Some(rest) = self.0.strip_prefix(b"}") {
            self.0 = rest;
            return Ok(None);
        }
        let (key, _) = self.take::<String>()?;
        self.expect(b':')?;
        Ok(Some(key))
    }

    fn node(
        &mut self,
        node: &mut Node,
        term: &impl Fn(&str) -> Option<&str>,
    ) -> Result<(), Diagnostic> {
        self.expect(b'{')?;
        while let Some(key) = self.key()? {
            let field = match term(&key) {
                Some("value") => node.value.as_deref_mut(),
                Some("min") => node.min.as_deref_mut(),
                Some("max") => node.max.as_deref_mut(),
                Some("nominal") => node.nominal.as_deref_mut(),
                _ => None,
            };
            if let Some(value) = field {
                self.literal(value)
                    .map_err(|error| error.with_subject(oce_diag::quoted_identifier(&node.id)))?;
            } else {
                self.take::<IgnoredAny>()?;
            }
        }
        Ok(())
    }

    fn literal(&mut self, value: &mut CxfValue) -> Result<(), Diagnostic> {
        if let CxfValue::List(items) = value {
            self.expect(b'[')?;
            for item in items {
                self.literal(item)?;
            }
            return self.expect(b']');
        }
        let (_, token) = self.take::<IgnoredAny>()?;
        if ambiguous(value) && !token.iter().any(|b| matches!(b, b'.' | b'e' | b'E')) {
            let integer = std::str::from_utf8(token)
                .ok()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| {
                    Diagnostic::error(
                        DiagCode::MalformedDocument,
                        "bare integer literal outside the i64 range",
                    )
                })?;
            *value = CxfValue::Int(integer);
        }
        Ok(())
    }
}
