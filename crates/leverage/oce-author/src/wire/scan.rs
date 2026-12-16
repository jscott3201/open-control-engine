//! The bounded lexical pass that runs before the typed parse.
//!
//! `serde_json` parses the closed DTOs, but it cannot see the bounds the wire form promises
//! (nesting depth, list lengths, string lengths), duplicate keys in an object it maps onto a
//! struct field it has already filled, control characters spelled as escapes, or the lexical
//! difference between an integer token too large for an `i64` and a real. This pass walks the
//! document once, iteratively bounded by [`MAX_WIRE_DEPTH`], and refuses those with a typed
//! [`WireError`]. It is not a second JSON parser: on anything it does not recognise as JSON it
//! stops and leaves the syntax error to `serde_json`, which reports it with a position.

use std::collections::BTreeSet;

use super::{Location, MAX_WIRE_DEPTH, MAX_WIRE_LIST_LEN, MAX_WIRE_STRING_BYTES, WireError};

/// Why the pass stopped early.
enum Halt {
    /// A typed refusal.
    Refuse(WireError),
    /// Not JSON this pass understands; the typed parse reports the syntax error.
    Defer,
}

type Step<T> = Result<T, Halt>;

/// Scan `text` for the bounds and lexical refusals. `Ok` means "nothing to refuse here", not
/// "valid JSON", and carries the byte offsets of every integer token spelled `-0`: `serde_json`
/// reads that token as the real `-0.0`, but it has no fraction or exponent, so it is the Integer
/// zero, and the caller blanks its sign before the typed parse.
pub(super) fn scan(text: &str) -> Result<Scan, WireError> {
    let mut scanner = Scanner {
        bytes: text.as_bytes(),
        at: 0,
        line: 1,
        line_start: 0,
        result: Scan::default(),
        records: 0,
        written_io: 0,
    };
    match scanner.document() {
        Ok(()) | Err(Halt::Defer) => Ok(scanner.result),
        Err(Halt::Refuse(error)) => Err(error),
    }
}

use crate::validate::Anchor;

#[derive(Default)]
pub(super) struct Scan {
    io: Vec<(Anchor, Location, std::ops::Range<usize>)>,
    pub(super) negative_zeros: Vec<usize>,
    /// First source string that fits as written but exceeds the canonical bound.
    pub(super) expanded_string: Option<Location>,
    // Only evidence fields, bounded by the record and boundary counts.
    fields: Vec<(Anchor, usize, &'static str, Location)>,
}

pub(super) fn io_path(anchor: Anchor) -> String {
    match anchor {
        Anchor::Input(i) => format!("inputs[{i}].io"),
        Anchor::Output(i) => format!("outputs[{i}].io"),
        _ => "io".into(),
    }
}

impl Scan {
    // A canonical ASCII label can expand. Only the original document has reportable positions.
    pub(super) fn io_location(&self, path: &str) -> Option<Location> {
        self.io
            .iter()
            .find(|(a, _, _)| io_path(*a) == path)
            .map(|(_, at, _)| *at)
    }

    pub(super) fn apply_io(
        &self,
        text: &str,
        model: &mut crate::Sequence,
    ) -> Result<(), WireError> {
        let mut budget = oce_api::engineering::IoBudget::default();
        for (anchor, at, range) in &self.io {
            let raw = &text[range.clone()];
            let fail = |name: Option<&str>, e| WireError::Io {
                fault: crate::IoFault::new(&model.io_subject(name), e),
                path: io_path(*anchor),
                at: Some(*at),
            };
            let (b, dir) = match *anchor {
                Anchor::Input(i) => (&model.inputs[i], crate::Dir::In),
                Anchor::Output(i) => (&model.outputs[i], crate::Dir::Out),
                _ => {
                    model.io = Some(budget.decode_root(raw).map_err(|e| fail(None, e))?);
                    continue;
                }
            };
            let settings = budget
                .decode_port(raw, dir)
                .map_err(|e| fail(Some(b.name.as_str()), e))?;
            match *anchor {
                Anchor::Input(i) => model.inputs[i].io = Some(settings),
                Anchor::Output(i) => model.outputs[i].io = Some(settings),
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn location(&self, anchor: Anchor, ordinal: usize, field: &str) -> Option<Location> {
        self.fields
            .iter()
            .find(|(a, i, key, _)| *a == anchor && *i == ordinal && *key == field)
            .map(|entry| entry.3)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Site {
    Root,
    Inputs,
    Outputs,
    Boundary(Anchor),
    Origin(Anchor),
    Records(Anchor),
    Record(Anchor, usize),
    Payload,
    Other,
}

struct Scanner<'a> {
    bytes: &'a [u8],
    at: usize,
    line: usize,
    line_start: usize,
    result: Scan,
    records: usize,
    written_io: usize,
}

impl<'a> Scanner<'a> {
    fn position(&self) -> Location {
        Location::new(self.line, self.at - self.line_start + 1)
    }

    fn refuse<T>(&self, make: impl FnOnce(Location) -> WireError) -> Step<T> {
        Err(Halt::Refuse(make(self.position())))
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(byte) = self.peek() {
            match byte {
                b' ' | b'\t' | b'\r' => self.at += 1,
                b'\n' => {
                    self.at += 1;
                    self.line += 1;
                    self.line_start = self.at;
                }
                _ => break,
            }
        }
    }

    fn expect(&mut self, byte: u8) -> Step<()> {
        if self.peek() == Some(byte) {
            self.at += 1;
            Ok(())
        } else {
            Err(Halt::Defer)
        }
    }

    fn document(&mut self) -> Step<()> {
        self.skip_whitespace();
        self.value(0, Site::Root)?;
        self.skip_whitespace();
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(Halt::Defer)
        }
    }

    /// One value at nesting `depth` (the number of enclosing objects and arrays).
    fn value(&mut self, depth: usize, site: Site) -> Step<()> {
        let rest = &self.bytes[self.at..];
        if rest.starts_with(b"NaN")
            || rest.starts_with(b"Infinity")
            || rest.starts_with(b"-Infinity")
        {
            return self.refuse(|at| WireError::NonFiniteNumber { at });
        }
        match self.peek() {
            Some(b'{') => self.object(depth + 1, site),
            Some(b'[') => self.array(depth + 1, site),
            Some(b'"') => self.string(site == Site::Payload).map(|_| ()),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b't') => self.word(b"true"),
            Some(b'f') => self.word(b"false"),
            Some(b'n') => self.word(b"null"),
            _ => Err(Halt::Defer),
        }
    }

    fn word(&mut self, word: &[u8]) -> Step<()> {
        if self.bytes[self.at..].starts_with(word) {
            self.at += word.len();
            Ok(())
        } else {
            Err(Halt::Defer)
        }
    }

    fn enter(&self, depth: usize) -> Step<()> {
        if depth > MAX_WIRE_DEPTH {
            return self.refuse(|at| WireError::TooDeep {
                at,
                limit: MAX_WIRE_DEPTH,
            });
        }
        Ok(())
    }

    fn object(&mut self, depth: usize, site: Site) -> Step<()> {
        self.enter(depth)?;
        self.expect(b'{')?;
        let mut keys = BTreeSet::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(());
        }
        loop {
            self.skip_whitespace();
            let key_at = self.position();
            let (start, end) = self.string(false)?;
            let bytes: &'a [u8] = self.bytes;
            let key: String =
                serde_json::from_slice(&bytes[start - 1..=end]).map_err(|_| Halt::Defer)?;
            let field = match (site, key.as_str()) {
                (Site::Root, "inputs") => Site::Inputs,
                (Site::Root, "outputs") => Site::Outputs,
                (Site::Boundary(anchor), "originSubject") => Site::Origin(anchor),
                (Site::Boundary(anchor), "records") => Site::Records(anchor),
                (Site::Record(..), "payload") => Site::Payload,
                _ => Site::Other,
            };
            if key == "io" {
                let anchor = match site {
                    Site::Root => Anchor::Sequence,
                    Site::Boundary(a) => a,
                    _ => Anchor::Sequence,
                };
                let fail = |kind, at| {
                    let path = io_path(anchor);
                    Halt::Refuse(WireError::Io {
                        fault: crate::IoFault::at(&path, kind, "io"),
                        path,
                        at: Some(at),
                    })
                };
                if !matches!(site, Site::Root | Site::Boundary(_)) {
                    return Err(fail(crate::IoFaultKind::Placement, key_at));
                }
                if keys.contains(&key) {
                    return Err(fail(crate::IoFaultKind::Duplicate, key_at));
                }
            }
            if !keys.insert(key.clone()) {
                let key = oce_api::quoted_identifier(&key);
                return Err(Halt::Refuse(WireError::DuplicateKey { key, at: key_at }));
            }
            self.skip_whitespace();
            self.expect(b':')?;
            self.skip_whitespace();
            let evidence = match site {
                Site::Root if key == "io" => Some((Anchor::Sequence, 0, "io")),
                Site::Boundary(anchor) if key == "io" => Some((anchor, 0, "io")),
                Site::Root if key == "originRoot" => Some((Anchor::Sequence, 0, "originRoot")),
                Site::Boundary(anchor) if key == "name" => Some((anchor, 0, "name")),
                Site::Origin(anchor) => ["direction", "iri"]
                    .into_iter()
                    .find(|s| *s == key)
                    .map(|name| (anchor, 0, name)),
                Site::Record(anchor, ordinal) => ["language", "version", "format", "payload"]
                    .into_iter()
                    .find(|s| *s == key)
                    .map(|name| (anchor, ordinal, name)),
                _ => None,
            };
            if let Some((anchor, ordinal, name)) = evidence {
                self.result
                    .fields
                    .push((anchor, ordinal, name, self.position()));
            }
            if key == "io" {
                let anchor = if let Site::Boundary(a) = site {
                    a
                } else {
                    Anchor::Sequence
                };
                self.settings(anchor)?;
            } else {
                self.value(depth, field)?;
            }
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(());
                }
                _ => return Err(Halt::Defer),
            }
        }
    }

    fn array(&mut self, depth: usize, site: Site) -> Step<()> {
        self.enter(depth)?;
        let opened = self.position();
        self.expect(b'[')?;
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(());
        }
        let limit = if matches!(site, Site::Records(_)) {
            oce_api::semantic::MAX_SUBJECT
        } else {
            MAX_WIRE_LIST_LEN
        };
        let mut len = 0usize;
        loop {
            let field = match site {
                Site::Inputs => Site::Boundary(Anchor::Input(len)),
                Site::Outputs => Site::Boundary(Anchor::Output(len)),
                Site::Records(anchor) => Site::Record(anchor, len),
                _ => Site::Other,
            };
            len += 1;
            if matches!(site, Site::Records(_)) {
                self.records += 1;
                if self.records > oce_api::semantic::MAX_RECORDS {
                    return Err(Halt::Refuse(WireError::ListTooLong {
                        at: opened,
                        limit: oce_api::semantic::MAX_RECORDS,
                    }));
                }
            }
            if len > limit {
                return Err(Halt::Refuse(WireError::ListTooLong { at: opened, limit }));
            }
            self.skip_whitespace();
            self.value(depth, field)?;
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(());
                }
                _ => return Err(Halt::Defer),
            }
        }
    }

    /// A string token; returns the byte range of its raw (still escaped) content.
    fn string(&mut self, payload: bool) -> Step<(usize, usize)> {
        let opened = self.position();
        self.expect(b'"')?;
        let start = self.at;
        loop {
            let Some(byte) = self.peek() else {
                return Err(Halt::Defer);
            };
            match byte {
                b'"' => break,
                b'\\' => {
                    self.at += 1;
                    match self.peek() {
                        Some(b'"' | b'\\' | b'/' | b'n') => self.at += 1,
                        Some(b'b' | b'f' | b'r' | b't') if payload => self.at += 1,
                        Some(b'b' | b'f' | b'r' | b't') => {
                            return self.refuse(|at| WireError::ControlCharacter { at });
                        }
                        Some(b'u') => {
                            let hex = self
                                .bytes
                                .get(self.at + 1..self.at + 5)
                                .ok_or(Halt::Defer)?;
                            let hex = std::str::from_utf8(hex).map_err(|_| Halt::Defer)?;
                            let code = u32::from_str_radix(hex, 16).map_err(|_| Halt::Defer)?;
                            if !payload
                                && (is_refused_control(code)
                                    || char::from_u32(code)
                                        .is_some_and(crate::text::is_bidi_control))
                            {
                                return self.refuse(|at| WireError::ControlCharacter { at });
                            }
                            self.at += 5;
                        }
                        _ => return Err(Halt::Defer),
                    }
                }
                0xe2 if self
                    .bytes
                    .get(self.at..self.at + 3)
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .is_some_and(|s| s.contains(crate::text::is_bidi_control)) =>
                {
                    return self.refuse(|at| WireError::ControlCharacter { at });
                }
                0x00..=0x1F | 0x7F => {
                    return self.refuse(|at| WireError::ControlCharacter { at });
                }
                // U+0080..U+009F (C1 controls) are 0xC2 0x80..=0x9F in UTF-8.
                0xC2 if self
                    .bytes
                    .get(self.at + 1)
                    .is_some_and(|next| (0x80..=0x9F).contains(next)) =>
                {
                    return self.refuse(|at| WireError::ControlCharacter { at });
                }
                _ => self.at += 1,
            }
        }
        let end = self.at;
        if end - start > MAX_WIRE_STRING_BYTES {
            return Err(Halt::Refuse(WireError::StringTooLong {
                at: Some(opened),
                limit: MAX_WIRE_STRING_BYTES,
            }));
        }
        // UTF-8 and short JSON escapes can grow at most threefold (é or
        // `\t` becomes six bytes). Keep the original opening quote, not the
        // position in the reordered, pretty-printed output. Defer refusal
        // until after the typed reader and semantic codec have succeeded.
        if self.result.expanded_string.is_none()
            && end - start > MAX_WIRE_STRING_BYTES / 3
            && self.bytes[start..end]
                .iter()
                .any(|b| !b.is_ascii() || *b == b'\\')
            && let Ok(text) = serde_json::from_slice::<String>(&self.bytes[start - 1..=end])
            && crate::json::wire_string_len(&text) > MAX_WIRE_STRING_BYTES
        {
            self.result.expanded_string = Some(opened);
        }
        self.at += 1;
        Ok((start, end))
    }

    // Keep raw decimals and duplicate keys intact. The typed reader still checks JSON syntax;
    // the shared codec checks the object after the enclosing identity is known.
    fn settings(&mut self, anchor: Anchor) -> Step<()> {
        let start = self.at;
        let at = self.position();
        let fail = |kind, field| {
            let path = io_path(anchor);
            Halt::Refuse(WireError::Io {
                fault: crate::IoFault::at(&path, kind, field),
                path,
                at: Some(at),
            })
        };
        if self.peek() != Some(b'{') {
            return Err(fail(crate::IoFaultKind::Shape, "object"));
        }
        let mut depth = 0;
        let mut quoted = false;
        let mut escaped = false;
        while let Some(c) = self.peek() {
            self.at += 1;
            if self.at - start > oce_api::engineering::MAX_SUBJECT {
                return Err(fail(crate::IoFaultKind::Limit, "bytes"));
            }
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                b'\\' if quoted => escaped = true,
                b'"' => quoted = !quoted,
                b'{' if !quoted => {
                    depth += 1;
                    if depth > 2 {
                        return Err(fail(crate::IoFaultKind::Shape, "object"));
                    }
                }
                b'[' if !quoted => return Err(fail(crate::IoFaultKind::Shape, "object")),
                b'}' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        self.written_io += self.at - start;
                        if self.written_io > oce_api::engineering::MAX_TOTAL {
                            return Err(fail(crate::IoFaultKind::Limit, "bytes"));
                        }
                        self.result.io.push((anchor, at, start..self.at));
                        return Ok(());
                    }
                }
                b'\n' => {
                    self.line += 1;
                    self.line_start = self.at;
                }
                _ => {}
            }
        }
        Err(Halt::Defer)
    }

    fn number(&mut self) -> Step<()> {
        let at = self.position();
        let start = self.at;
        while self
            .peek()
            .is_some_and(|b| matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
        {
            self.at += 1;
        }
        let token = std::str::from_utf8(&self.bytes[start..self.at]).map_err(|_| Halt::Defer)?;
        if token.contains(['.', 'e', 'E']) {
            let value: f64 = token.parse().map_err(|_| Halt::Defer)?;
            if !value.is_finite() {
                return Err(Halt::Refuse(WireError::NonFiniteNumber { at }));
            }
        } else if token == "-0" {
            self.result.negative_zeros.push(start);
        } else if token.parse::<i64>().is_err() {
            let digits = token.strip_prefix('-').unwrap_or(token);
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Halt::Refuse(WireError::IntegerOutOfRange { at }));
            }
            return Err(Halt::Defer);
        }
        Ok(())
    }
}

/// Control characters a wire string may not carry: C0 except line feed (a text value may span
/// lines, as the text form's `\n` escape allows), DEL and C1.
fn is_refused_control(code: u32) -> bool {
    (code < 0x20 && code != 0x0A) || (0x7F..=0x9F).contains(&code)
}
