//! Closed OCE-Point grammar and field-local resolution.
use super::{Fault, Result, json};
use oce_model::interface::{Claim, Pattern, Projection, Source};
use serde_json::Value;

struct Check(usize);
impl Check {
    fn require(&self, yes: bool, key: &'static str) -> Result<()> {
        if yes {
            Ok(())
        } else {
            Err(Fault::Projection.at(self.0, key))
        }
    }
    fn object(&self, v: &Value, key: &'static str, allowed: &[&str]) -> Result<()> {
        self.require(
            v.as_object()
                .is_some_and(|m| m.keys().all(|s| allowed.contains(&s.as_str()))),
            key,
        )
    }
    fn text(&self, v: &Value, key: &'static str, iri: bool) -> Result<String> {
        let s = v
            .as_str()
            .ok_or_else(|| Fault::Projection.at(self.0, key))?;
        if s.len()
            > if matches!(key, "binds" | "computation") {
                1024
            } else {
                256
            }
        {
            return Err(Fault::Limit.at(self.0, key));
        }
        self.require(!s.trim().is_empty() && (!iri || absolute(s)), key)?;
        Ok(s.to_owned())
    }
    fn list(&self, v: &Value, key: &'static str, empty: bool) -> Result<Vec<String>> {
        let a = v
            .as_array()
            .ok_or_else(|| Fault::Projection.at(self.0, key))?;
        self.require(empty || !a.is_empty(), key)?;
        let mut out = Vec::new();
        for item in a {
            let s = self.text(item, key, key == "inputs")?;
            self.require(key != "inputs" || !out.contains(&s), key)?;
            out.push(s);
        }
        Ok(out)
    }
    fn pattern(&self, v: &Value) -> Result<Claim> {
        self.object(
            v,
            "s223",
            &[
                "pattern",
                "property_class",
                "quantitykind",
                "unit",
                "medium",
                "aspects",
                "enumerationkind",
            ],
        )?;
        let nullable = |key: &'static str| match v.get(key) {
            Some(Value::Null) => Ok(None),
            Some(s) => self.text(s, key, false).map(Some),
            None => Err(Fault::Projection.at(self.0, key)),
        };
        Ok(Claim::Pattern(Box::new(Pattern {
            pattern: self.text(&v["pattern"], "pattern", false)?,
            property_class: self.text(&v["property_class"], "property_class", false)?,
            quantitykind: nullable("quantitykind")?,
            unit: nullable("unit")?,
            medium: nullable("medium")?,
            aspects: self.list(&v["aspects"], "aspects", true)?,
            enumerationkind: v
                .get("enumerationkind")
                .map(|_| nullable("enumerationkind"))
                .transpose()?,
        })))
    }
}

fn absolute(s: &str) -> bool {
    s.split_once(':').is_some_and(|(scheme, rest)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
            && !rest.is_empty()
            && !rest
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || "<>\"{}|\\^`".contains(c))
            && rest.match_indices('%').all(|(at, _)| {
                rest.as_bytes()
                    .get(at + 1..at + 3)
                    .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
            })
    })
}

pub(super) fn project(text: &str, ordinal: usize, out: &mut Projection) -> Result<()> {
    let v = json::payload(text, ordinal)?;
    let c = Check(ordinal);
    c.object(
        &v,
        "payload",
        &[
            "provisional",
            "name",
            "label",
            "class",
            "equipment",
            "unit",
            "sourceUnit",
            "tags",
            "component",
            "relation",
            "role",
            "belonging",
            "derivation",
            "s223",
        ],
    )?;
    let provisional = v
        .get("provisional")
        .map(|p| {
            p.as_bool()
                .ok_or_else(|| Fault::Projection.at(ordinal, "provisional"))
        })
        .transpose()?;
    let mut any = false;
    let mut add = |field: &'static str, claim: Claim| {
        any = true;
        let e = out.entry(field).or_default();
        for old in &e.sources {
            if old.claim != claim {
                if old.provisional == Some(false) && provisional == Some(false) {
                    e.conflict = true
                } else {
                    e.tentative_disagreement = true
                }
            }
        }
        if e.conflict {
            e.effective = None
        } else if provisional == Some(false) && e.effective.is_none() {
            e.effective = Some(e.sources.len())
        }
        e.sources.push(Source {
            ordinal,
            provisional,
            claim,
        });
    };
    for key in ["name", "label", "class", "equipment", "unit", "sourceUnit"] {
        if let Some(s) = v.get(key) {
            add(
                key,
                Claim::Text(c.text(s, key, matches!(key, "class" | "equipment" | "unit"))?),
            );
        }
    }
    if let Some(tags) = v.get("tags") {
        add("tags", Claim::Tags(c.list(tags, "tags", false)?))
    }
    if let Some(pattern) = v.get("s223") {
        add("s223", c.pattern(pattern)?)
    }
    let has = |key: &str| v.get(key).is_some();
    c.require(
        has("component") == has("relation")
            && [has("component"), has("role"), has("belonging")]
                .into_iter()
                .filter(|b| *b)
                .count()
                <= 1,
        "selector",
    )?;
    if let Some(comp) = v.get("component") {
        let relation = c.text(&v["relation"], "relation", false)?;
        c.require(
            matches!(
                relation.as_str(),
                "part" | "own equipment" | "serving equipment"
            ),
            "relation",
        )?;
        add(
            "selector",
            Claim::Component(c.text(comp, "component", true)?, relation),
        );
    }
    if let Some(role) = v.get("role") {
        c.object(role, "role", &["name", "binds"])?;
        add(
            "selector",
            Claim::Role(
                c.text(&role["name"], "name", false)?,
                c.text(&role["binds"], "binds", false)?,
            ),
        );
    }
    if let Some(scope) = v.get("belonging") {
        let s = c.text(scope, "belonging", false)?;
        c.require(matches!(s.as_str(), "site" | "space"), "belonging")?;
        add("selector", Claim::Scope(s));
    }
    if let Some(d) = v.get("derivation") {
        c.object(d, "derivation", &["function", "inputs", "computation"])?;
        let claim = match (d.get("function"), d.get("computation")) {
            (Some(f), None) => Claim::Function(
                c.text(f, "function", true)?,
                c.list(&d["inputs"], "inputs", false)?,
            ),
            (None, Some(p)) => Claim::Computation(
                c.text(p, "computation", false)?,
                c.list(&d["inputs"], "inputs", true)?,
            ),
            _ => return Err(Fault::Projection.at(ordinal, "derivation")),
        };
        add("derivation", claim);
    }
    c.require(any, "payload")
}
