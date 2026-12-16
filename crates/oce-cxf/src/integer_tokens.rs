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

use crate::{CxfDocument, CxfValue, JsonText, Node};

/// A bare overflow has at least 19 consecutive decimal digits. False positives in
/// strings, decimals and metadata only trigger a closer look.
pub(crate) fn may_need_check(bytes: &[u8]) -> bool {
    let mut digits = 0;
    let mut minus = false;
    for &byte in bytes {
        digits = if byte.is_ascii_digit() { digits + 1 } else { 0 };
        if digits == 19 || (minus && byte == b'0') {
            return true;
        }
        minus = byte == b'-';
    }
    false
}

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
/// aliases are still in `other` at parse, but in their fields after property normalization.
pub(crate) fn check(
    doc: &mut CxfDocument,
    bytes: &[u8],
    check_aliases: bool,
    term: impl Fn(&str) -> Option<&str>,
) -> Result<(), Diagnostic> {
    if !check_aliases
        && !doc.graph.iter().any(|node| {
            [&node.value, &node.min, &node.max, &node.nominal]
                .into_iter()
                .any(|field| field.as_deref().is_some_and(ambiguous))
        })
    {
        return Ok(());
    }
    let mut cursor = Cursor(bytes);
    cursor.expect(b'{')?;
    while let Some(key) = cursor.key()? {
        if key == "@graph" {
            cursor.expect(b'[')?;
            for (index, node) in doc.graph.iter_mut().enumerate() {
                cursor.node(node, index, &term)?;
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

/// Visit direct node properties in already-validated JSON. Reuse the literal
/// reader's token boundaries: no second tree, no expansion, no float reprinting.
pub(crate) fn visit_properties(
    bytes: &[u8],
    nodes: usize,
    mut visit: impl FnMut(usize, &str, &str),
) -> Result<(), Diagnostic> {
    let mut cursor = Cursor(bytes);
    cursor.expect(b'{')?;
    while let Some(key) = cursor.key()? {
        if key != "@graph" {
            cursor.take::<IgnoredAny>()?;
            continue;
        }
        cursor.expect(b'[')?;
        for index in 0..nodes {
            cursor.expect(b'{')?;
            while let Some(key) = cursor.key()? {
                let (_, token) = cursor.take::<IgnoredAny>()?;
                visit(
                    index,
                    &key,
                    std::str::from_utf8(token).map_err(|_| mismatch())?,
                );
            }
        }
        return cursor.expect(b']');
    }
    Err(mismatch())
}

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
        index: usize,
        term: &impl Fn(&str) -> Option<&str>,
    ) -> Result<(), Diagnostic> {
        self.expect(b'{')?;
        while let Some(key) = self.key()? {
            let locate = |mut error: Diagnostic| {
                let subject = if node.id.is_empty() {
                    format!("@graph[{index}]")
                } else {
                    oce_diag::quoted_identifier(&node.id)
                };
                error.message =
                    format!("`{}`: {}", crate::excerpt::quoted_key(&key), error.message);
                error.with_subject(subject)
            };
            let destination = term(&key);
            if matches!(destination, Some("value" | "min" | "max" | "nominal"))
                && let Some(held) = node.other.get(&key)
            {
                let (_, raw) = self.take::<IgnoredAny>()?;
                if may_need_check(raw) {
                    let corrected = Cursor(raw).alias(held).map_err(locate)?;
                    if let Some(value) = corrected {
                        node.other.insert(&key, value);
                    }
                }
                continue;
            }
            let field = match destination {
                Some("value") => node.value.as_deref_mut(),
                Some("min") => node.min.as_deref_mut(),
                Some("max") => node.max.as_deref_mut(),
                Some("nominal") => node.nominal.as_deref_mut(),
                _ => None,
            };
            if let Some(value) = field {
                self.literal(value).map_err(locate)?;
            } else {
                self.take::<IgnoredAny>()?;
            }
        }
        Ok(())
    }

    /// Walk the authored and canonical list in lockstep. Only bare `-0` needs a splice;
    /// copy canonical spans unchanged, treating objects (including extras) as opaque.
    fn alias(mut self, held: &JsonText) -> Result<Option<JsonText>, Diagnostic> {
        let text = held.as_str();
        let mut canonical = Cursor(text.as_bytes());
        let mut out = String::new();
        let mut start = 0;
        while !self.0.is_empty() {
            self.skip();
            if let Some(&bracket @ (b'[' | b']')) = self.0.first() {
                self.expect(bracket)?;
                canonical.expect(bracket)?;
                continue;
            }
            let (_, token) = self.take::<IgnoredAny>()?;
            canonical.skip();
            let offset = text.len() - canonical.0.len();
            canonical.take::<IgnoredAny>()?;
            if bare_integer(token)?.is_some() && token == b"-0" {
                out.push_str(&text[start..offset]);
                out.push('0');
                start = text.len() - canonical.0.len();
            }
        }
        if start == 0 {
            return Ok(None);
        }
        out.push_str(&text[start..]);
        Ok(Some(JsonText::from_canonical(out)))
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
        if ambiguous(value)
            && let Some(integer) = bare_integer(token)?
        {
            *value = CxfValue::Int(integer);
        }
        Ok(())
    }
}

fn bare_integer(token: &[u8]) -> Result<Option<i64>, Diagnostic> {
    if !matches!(token.first(), Some(b'-' | b'0'..=b'9'))
        || token.iter().any(|b| matches!(b, b'.' | b'e' | b'E'))
    {
        return Ok(None);
    }
    std::str::from_utf8(token)
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Some)
        .ok_or_else(|| {
            Diagnostic::error(
                DiagCode::MalformedDocument,
                "bare integer literal outside the i64 range",
            )
        })
}
