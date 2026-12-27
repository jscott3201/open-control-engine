//! Offline, checked exchange codec. The only interpreted language is OCE-Point 1.
use oce_model::interface::{Projection, SemanticRecord};
use std::fmt::Write;

mod json;
mod point;
#[cfg(test)]
mod tests;

/// Literal project property, never a vocabulary alias.
pub const PROPERTY: &str = "urn:oce:semantic-records";
/// Maximum bytes in the embedded array.
pub const MAX_ARRAY: usize = 512 * 1024;
/// Maximum decoded tuple bytes in a document.
pub const MAX_TOTAL: usize = 1024 * 1024;
/// Maximum number of records across a document.
pub const MAX_RECORDS: usize = 4096;
/// Maximum number of records per boundary.
pub const MAX_SUBJECT: usize = 16;
/// Maximum decoded bytes per payload.
pub const MAX_PAYLOAD: usize = 4096;
/// Maximum bytes per header.
pub const MAX_HEADER: usize = 128;

/// Bounded failure categories, never including authored payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fault {
    /// Invalid envelope shape or header.
    Shape,
    /// Invalid JSON string encoding.
    Encoding,
    /// Repeated decoded key.
    Duplicate,
    /// Malformed known payload.
    Projection,
    /// Inclusive ceiling exceeded.
    Limit,
}

/// First error in a subject's list.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("semantic-records {kind:?} at record {ordinal}, field {field}")]
#[non_exhaustive]
pub struct RecordError {
    /// Failure class.
    pub kind: Fault,
    /// Zero-based ordinal.
    pub ordinal: usize,
    /// Schema field or violated budget.
    pub field: &'static str,
}

impl RecordError {
    /// The refusal of `field` in the record `ordinal`, for a reader that finds a fault before
    /// these checks see the text.
    #[must_use]
    pub const fn new(kind: Fault, ordinal: usize, field: &'static str) -> Self {
        Self {
            kind,
            ordinal,
            field,
        }
    }
}

type Result<T> = std::result::Result<T, RecordError>;

impl Fault {
    fn at(self, ordinal: usize, field: &'static str) -> RecordError {
        RecordError::new(self, ordinal, field)
    }
}

/// Shared document limits. A failed conversion consumes no budget.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecordBudget {
    count: usize,
    bytes: usize,
}

impl RecordBudget {
    /// Decode one embedded JSON array and derive its indexed evidence.
    /// # Errors
    /// Rejects malformed or over-budget records, including invalid known payloads.
    pub fn decode(&mut self, array: &str) -> Result<(Vec<SemanticRecord>, Projection)> {
        let records = json::records(array, *self)?;
        let projection = self.check(&records)?;
        Ok((records, projection))
    }

    /// Validate authored tuples against the same limits as import.
    /// # Errors
    /// Rejects malformed or over-budget records.
    pub fn check(&mut self, records: &[SemanticRecord]) -> Result<Projection> {
        let mut next = *self;
        let mut projection = Projection::new();
        for (i, r) in records.iter().enumerate() {
            next.charge_record(i)?;
            for (key, text) in fields(r) {
                next.charge_bytes(i, key, text.len())?;
                if text.is_empty()
                    || (key != "payload"
                        && (text.trim() != text || !text.bytes().all(|b| (32..=126).contains(&b))))
                {
                    return Err(Fault::Shape.at(i, key));
                }
            }
            if !r
                .format
                .split_once('/')
                .is_some_and(|(a, b)| token(a) && token(b))
            {
                return Err(Fault::Shape.at(i, "format"));
            }
            if (r.language.as_str(), r.version.as_str(), r.format.as_str())
                == ("OCE-Point", "1", "application/json")
            {
                point::project(&r.payload, i, &mut projection)?;
            }
        }
        *self = next;
        Ok(projection)
    }

    /// Canonical embedded array, or omission for an empty list. Apply outer JSON quoting once.
    /// # Errors
    /// Rejects invalid records or exhausted document limits before writing.
    pub fn encode(&mut self, records: &[SemanticRecord]) -> Result<Option<String>> {
        if records.is_empty() {
            return Ok(None);
        }
        self.check(records)?;
        let mut out = String::from("[");
        for (i, r) in records.iter().enumerate() {
            if i != 0 {
                out.push(',')
            }
            out.push('{');
            for (key, s) in fields(r) {
                if key != "language" {
                    out.push(',')
                }
                let _ = write!(out, "\"{key}\":\"");
                for c in s.chars() {
                    match c {
                        '"' | '\\' => {
                            out.push('\\');
                            out.push(c);
                        }
                        c if c.is_control() => {
                            let _ = write!(out, "\\u{:04x}", c as u32);
                        }
                        _ => out.push(c),
                    }
                }
                out.push('"');
            }
            out.push('}');
        }
        out.push(']');
        // Even six bytes per decoded byte plus object syntax fits at 16 tuples.
        debug_assert!(out.len() <= MAX_ARRAY);
        Ok(Some(out))
    }

    fn charge_record(&mut self, i: usize) -> Result<()> {
        if i >= MAX_SUBJECT || self.count >= MAX_RECORDS {
            return Err(Fault::Limit.at(i, "records"));
        }
        self.count += 1;
        Ok(())
    }
    fn charge_bytes(&mut self, i: usize, key: &'static str, n: usize) -> Result<()> {
        if n > if key == "payload" {
            MAX_PAYLOAD
        } else {
            MAX_HEADER
        } || n > MAX_TOTAL - self.bytes
        {
            return Err(Fault::Limit.at(i, key));
        }
        self.bytes += n;
        Ok(())
    }
}

fn fields(r: &SemanticRecord) -> [(&'static str, &str); 4] {
    [
        ("language", &r.language),
        ("version", &r.version),
        ("format", &r.format),
        ("payload", &r.payload),
    ]
}

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}
