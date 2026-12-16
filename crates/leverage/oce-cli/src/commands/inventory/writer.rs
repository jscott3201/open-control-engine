//! Stage only the selected spelling. Every byte, including indentation and escapes,
//! goes through the same limit before the caller can commit a document.
use super::{Failure, Result};
use serde_json::Value;
use std::fmt::{self, Write};

pub(super) struct Writer {
    bytes: String,
    limit: usize,
    depth: usize,
    pub human: bool,
}

impl Write for Writer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.len() > self.limit - self.bytes.len() {
            return Err(fmt::Error);
        }
        let needed = self.bytes.len() + s.len();
        if needed > self.bytes.capacity() {
            // A large first chunk need not be a power of two. Cap geometric
            // growth too, so the last reserve cannot overshoot the allowance.
            let target = needed
                .checked_next_power_of_two()
                .unwrap_or(self.limit)
                .min(self.limit);
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(|_| fmt::Error)?;
        }
        self.bytes.push_str(s);
        Ok(())
    }
}

impl From<fmt::Error> for Failure {
    fn from(_: fmt::Error) -> Self {
        Self::Size
    }
}

impl Writer {
    pub fn new(human: bool, limit: usize) -> Self {
        Self {
            bytes: String::new(),
            limit,
            depth: 0,
            human,
        }
    }

    pub fn finish(mut self) -> Result<String> {
        if !self.bytes.ends_with('\n') {
            self.write_char('\n')?;
        }
        Ok(self.bytes)
    }

    pub fn string(&mut self, s: &str) -> Result<()> {
        // No escaping can make this shorter. In particular, never rescan
        // a long shared path after the remaining allowance is exhausted.
        if s.len().saturating_add(2) > self.limit - self.bytes.len() {
            return Err(Failure::Size);
        }
        self.write_char('"')?;
        let mut start = 0;
        for (i, c) in s.char_indices() {
            if c != '"' && c != '\\' && !oce_api::is_cxf_invisible(c) {
                continue;
            }
            self.write_str(&s[start..i])?;
            start = i + c.len_utf8();
            match c {
                '"' | '\\' => write!(self, "\\{c}")?,
                _ if self.human => write!(self, "\\u{{{:04X}}}", c as u32)?,
                '\n' => self.write_str("\\n")?,
                '\r' => self.write_str("\\r")?,
                '\t' => self.write_str("\\t")?,
                _ => {
                    for unit in c.encode_utf16(&mut [0; 2]) {
                        write!(self, "\\u{unit:04x}")?;
                    }
                }
            }
        }
        self.write_str(&s[start..])?;
        self.write_char('"')?;
        Ok(())
    }

    pub fn optional(&mut self, s: Option<&str>) -> Result<()> {
        match s {
            Some(s) => self.string(s),
            None => Ok(self.write_str("null")?),
        }
    }

    fn indent(&mut self) -> Result<()> {
        if !self.human {
            self.write_char('\n')?;
            for _ in 0..self.depth {
                self.write_str("  ")?;
            }
        }
        Ok(())
    }
    pub fn begin(&mut self, c: char) -> Result<()> {
        self.write_char(c)?;
        self.depth += 1;
        Ok(())
    }
    pub fn end(&mut self, c: char) -> Result<()> {
        self.depth -= 1;
        if !self.bytes.ends_with(['[', '{']) {
            self.indent()?;
        }
        self.write_char(c)?;
        Ok(())
    }
    pub fn item(&mut self) -> Result<()> {
        if !self.bytes.ends_with(['[', '{']) {
            self.write_char(',')?;
        }
        self.indent()
    }
    pub fn key(&mut self, k: &str) -> Result<()> {
        self.item()?;
        self.string(k)?;
        self.write_str(": ")?;
        Ok(())
    }
    pub fn field(&mut self, k: &str, v: &Value) -> Result<()> {
        self.key(k)?;
        self.value(v)
    }
    pub fn text(&mut self, k: &str, v: Option<&str>) -> Result<()> {
        self.key(k)?;
        self.optional(v)
    }
    pub fn value(&mut self, v: &Value) -> Result<()> {
        match v {
            Value::String(s) => self.string(s),
            Value::Object(m) => {
                self.begin('{')?;
                for (k, v) in m {
                    self.field(k, v)?;
                }
                self.end('}')
            }
            Value::Array(a) => {
                self.begin('[')?;
                for v in a {
                    self.item()?;
                    self.value(v)?;
                }
                self.end(']')
            }
            _ => Ok(write!(self, "{v}")?),
        }
    }
}
