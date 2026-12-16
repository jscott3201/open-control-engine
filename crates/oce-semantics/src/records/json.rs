//! Restricted JSON grammar. Admit a string's decoded size before materializing it.
use super::{
    Fault, MAX_ARRAY, MAX_HEADER, MAX_PAYLOAD, MAX_TOTAL, RecordBudget, Result, SemanticRecord,
};
use serde_json::{Map, Value};

struct Reader<'a> {
    tail: &'a str,
    ordinal: usize,
    values: usize,
    fault: Fault,
}

impl Reader<'_> {
    fn eat(&mut self, s: &str) -> bool {
        self.tail = self.tail.trim_start_matches([' ', '\t', '\r', '\n']);
        if let Some(rest) = self.tail.strip_prefix(s) {
            self.tail = rest;
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.fault.at(self.ordinal, "json"))
        }
    }
    fn end(&mut self) -> Result<()> {
        self.eat("");
        if self.tail.is_empty() {
            Ok(())
        } else {
            Err(self.fault.at(self.ordinal, "json"))
        }
    }
    fn string(&mut self, field: &'static str, max: usize) -> Result<String> {
        self.need("\"")?;
        let start = self.tail;
        let bad = || Fault::Encoding.at(self.ordinal, field);
        let mut n = 0;
        loop {
            let c = self.tail.chars().next().ok_or_else(bad)?;
            self.tail = &self.tail[c.len_utf8()..];
            if c == '"' {
                break;
            }
            n += if c == '\\' {
                let esc = self.tail.get(..1).ok_or_else(bad)?;
                self.tail = &self.tail[1..];
                if esc == "u" {
                    let hex = self.tail.get(..4).ok_or_else(bad)?;
                    let code = u16::from_str_radix(hex, 16).map_err(|_| bad())?;
                    self.tail = &self.tail[4..];
                    // A valid surrogate pair contributes four UTF-8 bytes in total.
                    char::from_u32(code.into()).map_or(2, char::len_utf8)
                } else {
                    1
                }
            } else {
                c.len_utf8()
            };
            if n > max {
                return Err(Fault::Limit.at(self.ordinal, field));
            }
        }
        let token = &start[..start.len() - self.tail.len()];
        serde_json::from_str(&format!("\"{token}")).map_err(|_| bad())
    }
    fn value(&mut self, depth: usize) -> Result<Value> {
        self.values += 1;
        if self.values > 256 {
            return Err(Fault::Limit.at(self.ordinal, "values"));
        }
        if self.eat("{") {
            if depth >= 8 {
                return Err(Fault::Limit.at(self.ordinal, "depth"));
            }
            let mut map = Map::new();
            if !self.eat("}") {
                loop {
                    let key = self.string("key", 256)?;
                    if map.contains_key(&key) {
                        return Err(Fault::Duplicate.at(self.ordinal, "payload"));
                    }
                    self.need(":")?;
                    map.insert(key, self.value(depth + 1)?);
                    if self.eat("}") {
                        break;
                    }
                    self.need(",")?;
                }
            }
            Ok(Value::Object(map))
        } else if self.eat("[") {
            if depth >= 8 {
                return Err(Fault::Limit.at(self.ordinal, "depth"));
            }
            let mut list = Vec::new();
            if !self.eat("]") {
                loop {
                    if list.len() == 16 {
                        return Err(Fault::Limit.at(self.ordinal, "list"));
                    }
                    list.push(self.value(depth + 1)?);
                    if self.eat("]") {
                        break;
                    }
                    self.need(",")?;
                }
            }
            Ok(Value::Array(list))
        } else if self.eat("true") {
            Ok(Value::Bool(true))
        } else if self.eat("false") {
            Ok(Value::Bool(false))
        } else if self.eat("null") {
            Ok(Value::Null)
        } else {
            self.string("payload", 1024).map(Value::String)
        }
    }
}

pub(super) fn payload(text: &str, ordinal: usize) -> Result<Value> {
    let mut r = Reader {
        tail: text,
        ordinal,
        values: 0,
        fault: Fault::Projection,
    };
    let value = r.value(0)?;
    r.end()?;
    Ok(value)
}

pub(super) fn records(text: &str, mut budget: RecordBudget) -> Result<Vec<SemanticRecord>> {
    if text.len() > MAX_ARRAY {
        return Err(Fault::Limit.at(0, "array"));
    }
    let mut r = Reader {
        tail: text,
        ordinal: 0,
        values: 0,
        fault: Fault::Shape,
    };
    let mut out = Vec::new();
    r.need("[")?;
    if !r.eat("]") {
        loop {
            let i = out.len();
            r.ordinal = i;
            budget.charge_record(i)?;
            r.need("{")?;
            let mut fields = [None, None, None, None];
            const KEYS: [&str; 4] = ["language", "version", "format", "payload"];
            loop {
                let key = r.string("key", MAX_HEADER)?;
                let pos = KEYS
                    .iter()
                    .position(|&k| k == key)
                    .ok_or_else(|| Fault::Shape.at(i, "key"))?;
                let field = KEYS[pos];
                if fields[pos].is_some() {
                    return Err(Fault::Duplicate.at(i, field));
                }
                r.need(":")?;
                let max = if pos == 3 { MAX_PAYLOAD } else { MAX_HEADER };
                let s = r.string(field, max.min(MAX_TOTAL - budget.bytes))?;
                budget.charge_bytes(i, field, s.len())?;
                fields[pos] = Some(s);
                if r.eat("}") {
                    break;
                }
                r.need(",")?;
            }
            let [language, version, format, payload] = fields;
            out.push(SemanticRecord {
                language: language.ok_or_else(|| Fault::Shape.at(i, "language"))?,
                version: version.ok_or_else(|| Fault::Shape.at(i, "version"))?,
                format: format.ok_or_else(|| Fault::Shape.at(i, "format"))?,
                payload: payload.ok_or_else(|| Fault::Shape.at(i, "payload"))?,
            });
            if r.eat("]") {
                break;
            }
            r.need(",")?;
        }
    }
    r.end()?;
    Ok(out)
}
