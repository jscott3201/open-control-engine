//! Evaluate the request schema. Only the JSON Schema 2020-12 keywords it uses are known, and any
//! other one panics, so the schema cannot grow a rule that no test applies.
use super::J;
use std::{
    cell::RefCell,
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

pub struct Schema {
    root: J,
    // Every site IRI meets the same three patterns in every edited document.
    matched: RefCell<BTreeMap<(String, String), bool>>,
}

impl Schema {
    pub fn new(text: &str) -> Self {
        let root: J = serde_json::from_str(text).unwrap();
        assert_eq!(
            root["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        Self {
            root,
            matched: RefCell::default(),
        }
    }
    /// Whether the schema accepts this document.
    pub fn accepts(&self, document: &J) -> bool {
        self.holds(&self.root, document)
    }
    /// Whether one definition accepts this value.
    pub fn definition_accepts(&self, name: &str, value: &J) -> bool {
        self.holds(self.definition(name), value)
    }
    /// Every closed list of strings, as (pointer, allowed values).
    pub fn enumerations(&self) -> Vec<(String, Vec<String>)> {
        fn walk(schema: &J, at: &str, out: &mut Vec<(String, Vec<String>)>) {
            match schema {
                J::Object(members) => {
                    for (key, value) in members {
                        if key == "enum" {
                            let values = value.as_array().unwrap();
                            let values = values.iter().map(|v| v.as_str().unwrap().to_owned());
                            out.push((at.to_owned(), values.collect()));
                        }
                        walk(value, &format!("{at}/{key}"), out);
                    }
                }
                J::Array(items) => {
                    for (i, value) in items.iter().enumerate() {
                        walk(value, &format!("{at}/{i}"), out);
                    }
                }
                _ => (),
            }
        }
        let mut out = vec![];
        walk(&self.root, "", &mut out);
        out
    }
    fn definition(&self, name: &str) -> &J {
        let found = &self.root["$defs"][name];
        assert!(found.is_object(), "no definition {name}");
        found
    }
    fn holds(&self, schema: &J, v: &J) -> bool {
        if let Some(always) = schema.as_bool() {
            return always;
        }
        let schema = schema.as_object().expect("a schema");
        schema.iter().all(|(key, rule)| match key.as_str() {
            "$schema" | "$id" | "$comment" | "$defs" | "title" | "description" => true,
            "$ref" => {
                let name = rule.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
                self.holds(self.definition(name), v)
            }
            "type" => match rule.as_str().unwrap() {
                "null" => v.is_null(),
                "boolean" => v.is_boolean(),
                "string" => v.is_string(),
                "array" => v.is_array(),
                "object" => v.is_object(),
                "number" => v.is_number(),
                // By value, whatever the spelling: 1.0 is an integer.
                "integer" => v.as_f64().is_some_and(|n| n.fract() == 0.0),
                other => panic!("unknown type {other}"),
            },
            "const" => v == rule,
            "enum" => list(rule).contains(v),
            "not" => !self.holds(rule, v),
            "allOf" => list(rule).iter().all(|s| self.holds(s, v)),
            "oneOf" => list(rule).iter().filter(|s| self.holds(s, v)).count() == 1,
            // A keyword says nothing about a value of another type.
            "minLength" => v.as_str().is_none_or(|s| s.chars().count() >= size(rule)),
            "maxLength" => v.as_str().is_none_or(|s| s.chars().count() <= size(rule)),
            "pattern" => v
                .as_str()
                .is_none_or(|s| self.matches(rule.as_str().unwrap(), s)),
            "minimum" => !v.is_number() || compare(v, rule) != Ordering::Less,
            "maximum" => !v.is_number() || compare(v, rule) != Ordering::Greater,
            "minItems" => v.as_array().is_none_or(|a| a.len() >= size(rule)),
            "maxItems" => v.as_array().is_none_or(|a| a.len() <= size(rule)),
            "uniqueItems" => {
                assert_eq!(rule, &J::Bool(true));
                v.as_array().is_none_or(|a| {
                    a.iter().map(J::to_string).collect::<BTreeSet<_>>().len() == a.len()
                })
            }
            "contains" => v
                .as_array()
                .is_none_or(|a| a.iter().any(|x| self.holds(rule, x))),
            "prefixItems" => v
                .as_array()
                .is_none_or(|a| a.iter().zip(list(rule)).all(|(x, s)| self.holds(s, x))),
            "items" => {
                let before = schema.get("prefixItems").map_or(0, |p| list(p).len());
                v.as_array()
                    .is_none_or(|a| a.iter().skip(before).all(|x| self.holds(rule, x)))
            }
            "required" => v.as_object().is_none_or(|o| {
                let mut names = list(rule).iter().map(|k| k.as_str().unwrap());
                names.all(|k| o.contains_key(k))
            }),
            "properties" => v.as_object().is_none_or(|o| {
                o.iter()
                    .all(|(k, x)| rule.get(k).is_none_or(|s| self.holds(s, x)))
            }),
            "additionalProperties" => v.as_object().is_none_or(|o| {
                let named = &schema["properties"];
                o.iter()
                    .all(|(k, x)| named.get(k).is_some() || self.holds(rule, x))
            }),
            other => panic!("the tests do not evaluate the keyword {other}"),
        })
    }
    fn matches(&self, pattern: &str, text: &str) -> bool {
        let key = (pattern.to_owned(), text.to_owned());
        *self
            .matched
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| Pattern::parse(pattern).matches(text))
    }
}
fn list(rule: &J) -> &Vec<J> {
    rule.as_array().expect("a list")
}
fn size(rule: &J) -> usize {
    rule.as_u64().expect("a count").try_into().unwrap()
}
fn compare(a: &J, b: &J) -> Ordering {
    let whole = |v: &J| {
        v.as_i64()
            .map(i128::from)
            .or_else(|| v.as_u64().map(i128::from))
    };
    match (whole(a), whole(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => a.as_f64().partial_cmp(&b.as_f64()).unwrap(),
    }
}

/// The regular expressions the schema uses: anchored at the start, with sets, groups,
/// alternatives and counts. The positions reached are kept as a set, so no pattern backtracks.
struct Pattern {
    body: Choice,
    to_end: bool,
}
type Choice = Vec<Vec<Item>>;
struct Item {
    atom: Atom,
    min: usize,
    max: usize,
}
enum Atom {
    Set {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
    Group(Choice),
}

impl Pattern {
    fn parse(source: &str) -> Self {
        let source = source.strip_prefix('^').expect("an anchored pattern");
        let (source, to_end) = source
            .strip_suffix('$')
            .map_or((source, false), |s| (s, true));
        let mut rest: Vec<char> = source.chars().rev().collect();
        let body = choice(&mut rest);
        assert!(rest.is_empty(), "trailing syntax in {source}");
        Self { body, to_end }
    }
    fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        let ends = any(&self.body, &text, &BTreeSet::from([0]));
        if self.to_end {
            ends.contains(&text.len())
        } else {
            !ends.is_empty()
        }
    }
}
// `rest` is reversed: its last character is the next one.
fn choice(rest: &mut Vec<char>) -> Choice {
    let mut branches = vec![vec![]];
    while let Some(&c) = rest.last() {
        match c {
            ')' => break,
            '|' => {
                rest.pop();
                branches.push(vec![]);
            }
            _ => {
                let atom = atom(rest);
                let (min, max) = count(rest);
                branches.last_mut().unwrap().push(Item { atom, min, max });
            }
        }
    }
    branches
}
fn atom(rest: &mut Vec<char>) -> Atom {
    match rest.last() {
        Some('(') => {
            rest.pop();
            let group = choice(rest);
            assert_eq!(rest.pop(), Some(')'));
            Atom::Group(group)
        }
        Some('[') => {
            rest.pop();
            let negated = rest.pop_if(|c| *c == '^').is_some();
            let mut ranges = vec![];
            while rest.last() != Some(&']') {
                let low = literal(rest);
                let next = rest.len().checked_sub(2).map(|i| rest[i]);
                let high = if rest.last() == Some(&'-') && next != Some(']') {
                    rest.pop();
                    literal(rest)
                } else {
                    low
                };
                ranges.push((low, high));
            }
            rest.pop();
            Atom::Set { negated, ranges }
        }
        Some('.' | '$' | '^' | '*' | '+' | '?' | '{') | None => panic!("unsupported syntax"),
        _ => {
            let c = literal(rest);
            Atom::Set {
                negated: false,
                ranges: vec![(c, c)],
            }
        }
    }
}
fn literal(rest: &mut Vec<char>) -> char {
    let c = rest.pop().unwrap();
    if c != '\\' {
        return c;
    }
    match rest.pop().unwrap() {
        'x' => {
            let hex: String = [rest.pop().unwrap(), rest.pop().unwrap()].iter().collect();
            char::from(u8::from_str_radix(&hex, 16).unwrap())
        }
        c => {
            assert!(c.is_ascii_punctuation(), "unsupported escape \\{c}");
            c
        }
    }
}
fn count(rest: &mut Vec<char>) -> (usize, usize) {
    let range = match rest.last() {
        Some('*') => (0, usize::MAX),
        Some('+') => (1, usize::MAX),
        Some('?') => (0, 1),
        Some('{') => {
            rest.pop();
            let mut body = String::new();
            while rest.last() != Some(&'}') {
                body.push(rest.pop().unwrap());
            }
            let (min, max) = body.split_once(',').unwrap_or((&body, &body));
            (min.parse().unwrap(), max.parse().unwrap())
        }
        _ => return (1, 1),
    };
    rest.pop();
    range
}
fn any(branches: &Choice, text: &[char], starts: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut ends = BTreeSet::new();
    for branch in branches {
        let mut at = starts.clone();
        for item in branch {
            at = repeat(item, text, at);
        }
        ends.extend(at);
    }
    ends
}
fn repeat(item: &Item, text: &[char], starts: BTreeSet<usize>) -> BTreeSet<usize> {
    let mut ends = BTreeSet::new();
    let mut at = starts;
    for done in 0..=item.max {
        if done >= item.min {
            at.retain(|i| !ends.contains(i));
            ends.extend(&at);
        }
        if at.is_empty() || done == item.max {
            break;
        }
        at = match &item.atom {
            Atom::Group(choice) => any(choice, text, &at),
            Atom::Set { negated, ranges } => at
                .iter()
                .filter(|&&i| {
                    text.get(i)
                        .is_some_and(|c| ranges.iter().any(|(a, b)| a <= c && c <= b) != *negated)
                })
                .map(|i| i + 1)
                .collect(),
        };
    }
    ends
}

#[test]
fn patterns_match_as_written() {
    for (pattern, yes, no) in [
        ("^a{2}$", &["aa"][..], &["a", "aaa", ""][..]),
        (
            "^(0|-?[1-9][0-9]{0,2})$",
            &["0", "-7", "123"],
            &["00", "-0", "1234", "-"],
        ),
        ("^index:", &["index:", "index:4"], &["inde", "an index:"]),
        (
            "^[^\\x00-\\x9f]+$",
            &["é", "\u{10ffff}"],
            &["e", "\u{9f}", "", "é "],
        ),
        ("^(a|bc)*d?$", &["", "abca", "d", "bcd"], &["b", "dd", "ac"]),
        ("^[a\\]-]+$", &["a]-"], &["\\", "b"]),
    ] {
        let parsed = Pattern::parse(pattern);
        for text in yes {
            assert!(parsed.matches(text), "{pattern} on {text:?}");
        }
        for text in no {
            assert!(!parsed.matches(text), "{pattern} on {text:?}");
        }
    }
}
