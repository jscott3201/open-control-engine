//! Project the checked claims without ever parsing or normalizing the original tuples.
use super::{Failure, Result, Writer};
use oce_api::semantic::{Claim, Declaration};
use serde_json::json;
use std::fmt::Write;

const FIELDS: [&str; 10] = [
    "class",
    "derivation",
    "equipment",
    "label",
    "name",
    "s223",
    "selector",
    "sourceUnit",
    "tags",
    "unit",
];

fn strings(w: &mut Writer, values: &[String]) -> Result<()> {
    w.begin('[')?;
    for v in values {
        w.item()?;
        w.string(v)?;
    }
    w.end(']')
}

fn claim(w: &mut Writer, c: &Claim) -> Result<()> {
    if w.human
        && let Claim::Text(value) = c
    {
        w.write_str("text ")?;
        return w.string(value);
    }
    w.begin('{')?;
    match c {
        Claim::Text(value) | Claim::Scope(value) => {
            w.text(
                "kind",
                Some(if matches!(c, Claim::Scope(_)) {
                    "scope"
                } else {
                    "text"
                }),
            )?;
            w.text("value", Some(value))?;
        }
        Claim::Tags(values) => {
            w.text("kind", Some("tags"))?;
            w.key("values")?;
            strings(w, values)?;
        }
        Claim::Component(name, relation) => {
            w.text("component", Some(name))?;
            w.text("kind", Some("component"))?;
            w.text("relation", Some(relation))?;
        }
        Claim::Role(name, binds) => {
            w.text("binds", Some(binds))?;
            w.text("kind", Some("role"))?;
            w.text("name", Some(name))?;
        }
        Claim::Function(name, inputs) | Claim::Computation(name, inputs) => {
            let kind = if matches!(c, Claim::Function(..)) {
                "function"
            } else {
                "computation"
            };
            w.text(kind, Some(name))?;
            w.key("inputs")?;
            strings(w, inputs)?;
            w.text("kind", Some(kind))?;
        }
        Claim::Pattern(p) => {
            w.key("aspects")?;
            strings(w, &p.aspects)?;
            if let Some(term) = &p.enumerationkind {
                w.text("enumerationkind", term.as_deref())?;
            } else if w.human {
                w.key("enumerationkind")?;
                w.write_str("absent")?;
            }
            w.text("kind", Some("pattern"))?;
            w.text("medium", p.medium.as_deref())?;
            w.text("pattern", Some(&p.pattern))?;
            w.text("property_class", Some(&p.property_class))?;
            w.text("quantitykind", p.quantitykind.as_deref())?;
            w.text("unit", p.unit.as_deref())?;
        }
    }
    w.end('}')
}

fn records(w: &mut Writer, d: &Declaration) -> Result<()> {
    if !w.human {
        w.begin('[')?;
    }
    for (i, r) in d.records.iter().enumerate() {
        let opaque = (r.language.as_str(), r.version.as_str(), r.format.as_str())
            != ("OCE-Point", "1", "application/json");
        if w.human {
            write!(w, "    record {i} opaque={opaque}")?;
            for s in [&r.language, &r.version, &r.format, &r.payload] {
                w.write_char(' ')?;
                w.string(s)?;
            }
            w.write_char('\n')?;
        } else {
            w.item()?;
            w.begin('{')?;
            w.text("format", Some(&r.format))?;
            w.text("language", Some(&r.language))?;
            w.field("opaque", &json!(opaque))?;
            w.field("ordinal", &json!(i))?;
            w.text("payload", Some(&r.payload))?;
            w.text("version", Some(&r.version))?;
            w.end('}')?;
        }
    }
    if !w.human {
        w.end(']')?;
    }
    Ok(())
}

pub(super) fn write(w: &mut Writer, d: &Declaration) -> Result<()> {
    if w.human {
        records(w, d)?;
    } else {
        w.begin('{')?;
        w.key("fields")?;
        w.begin('{')?;
    }
    for (&name, e) in &d.projection {
        if !FIELDS.contains(&name) {
            return Err(Failure::Inconsistent);
        }
        let effective = e
            .effective
            .map(|i| {
                e.sources
                    .get(i)
                    .map(|s| s.ordinal)
                    .ok_or(Failure::Inconsistent)
            })
            .transpose()?;
        let status = if e.conflict {
            "disputed"
        } else if effective.is_some() {
            "confirmed"
        } else {
            "tentative"
        };
        if w.human {
            writeln!(
                w,
                "    {name} {status} effective_ordinal={} conflict={} tentative_disagreement={}",
                json!(effective),
                e.conflict,
                e.tentative_disagreement
            )?;
        } else {
            w.key(name)?;
            w.begin('{')?;
            w.field("conflict", &json!(e.conflict))?;
            w.field("effective_ordinal", &json!(effective))?;
            w.key("sources")?;
            w.begin('[')?;
        }
        for s in &e.sources {
            if w.human {
                write!(
                    w,
                    "      ordinal={} provisional={} ",
                    s.ordinal,
                    json!(s.provisional)
                )?;
                claim(w, &s.claim)?;
                w.write_char('\n')?;
            } else {
                w.item()?;
                w.begin('{')?;
                w.key("claim")?;
                claim(w, &s.claim)?;
                w.field("ordinal", &json!(s.ordinal))?;
                w.field("provisional", &json!(s.provisional))?;
                w.end('}')?;
            }
        }
        if !w.human {
            w.end(']')?;
            w.text("status", Some(status))?;
            w.field("tentative_disagreement", &json!(e.tentative_disagreement))?;
            w.end('}')?;
        }
    }
    if w.human {
        w.write_str("    missing:")?;
    } else {
        w.end('}')?;
        w.key("missing")?;
        w.begin('[')?;
    }
    for name in FIELDS {
        if !d.projection.contains_key(name) {
            if w.human {
                write!(w, " {name}")?;
            } else {
                w.item()?;
                w.string(name)?;
            }
        }
    }
    if w.human {
        w.write_char('\n')?;
    } else {
        w.end(']')?;
        w.key("records")?;
        records(w, d)?;
        w.end('}')?;
    }
    Ok(())
}
