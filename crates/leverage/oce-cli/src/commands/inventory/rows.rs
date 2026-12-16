//! Three views of the same load; list selection never controls frame membership.
use super::{Failure, Inventory, Result, View, Writer, direction, evidence};
use oce_api::{
    IoClass, PointDirection, SignalDomain, ValueType,
    engineering::{Dir, Physical, PortSettings, TrendCadence},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write};

fn real(bits: u64) -> Result<Value> {
    let value = f64::from_bits(bits);
    if !value.is_finite() {
        return Err(Failure::Inconsistent);
    }
    Ok(json!({"bits":format!("{bits:016x}"),"value":value}))
}

fn domain(w: &mut Writer, domain: Option<SignalDomain>) -> Result<()> {
    let Some(domain) = domain else {
        return w.value(&Value::Null);
    };
    let value = match domain {
        SignalDomain::Real { min, max } => {
            json!({"kind":"Real","max":max.map(real).transpose()?,"min":min.map(real).transpose()?})
        }
        SignalDomain::Integer { min, max } => {
            json!({"kind":"Integer","min":min.to_string(),"max":max.to_string()})
        }
        SignalDomain::Boolean => json!({"kind":"Boolean"}),
        SignalDomain::Enumeration { class, last } => {
            let name = oce_api::enumeration_class_path(class).ok_or(Failure::Inconsistent)?;
            json!({"class":name,"kind":"Enum","min":1,"max":last})
        }
    };
    if !w.human {
        return w.value(&value);
    }
    w.write_str(value["kind"].as_str().ok_or(Failure::Inconsistent)?)?;
    if let Some(class) = value["class"].as_str() {
        w.write_char(' ')?;
        w.string(class)?;
    }
    if value.get("min").is_some() {
        w.write_str(" [")?;
        for key in ["min", "max"] {
            if key == "max" {
                w.write_char(',')?;
            }
            let end = &value[key];
            if let Some(bits) = end["bits"].as_str() {
                write!(w, "{} ({bits})", end["value"])?;
            } else if let Some(integer) = end.as_str() {
                w.write_str(integer)?;
            } else {
                w.value(end)?;
            }
        }
        w.write_char(']')?;
    }
    Ok(())
}

fn settings(w: &mut Writer, io: Option<PortSettings>) -> Result<()> {
    let Some(io) = io else {
        if w.human {
            w.write_str("    settings=null\n")?;
        } else {
            w.value(&Value::Null)?;
        }
        return Ok(());
    };
    let physical = io.physical.map(|p| match p {
        Physical::Sensor => "sensor",
        Physical::Actuator => "actuator",
        Physical::Software => "software",
    });
    if w.human {
        write!(
            w,
            "    physical={} hardwired={} trend=",
            physical.unwrap_or("null"),
            json!(io.hardwired)
        )?;
    } else {
        w.begin('{')?;
        w.field("hardwired", &json!(io.hardwired))?;
        w.text("physical", physical)?;
        w.key("trend")?;
    }
    if let Some(t) = io.trend {
        let cadence = match t.cadence() {
            TrendCadence::OnChange => "on-change",
            TrendCadence::Periodic(_) => "periodic",
        };
        let seconds = real(t.interval.to_bits())?;
        if w.human {
            write!(
                w,
                "{cadence} {} s ({:016x}) enable={} enabled={}",
                seconds["value"],
                t.interval.to_bits(),
                json!(t.enable),
                t.enabled()
            )?;
        } else {
            w.value(&json!({"cadence":cadence,"enable":t.enable,"enabled":t.enabled(),"interval_seconds":seconds}))?;
        }
    } else {
        w.value(&Value::Null)?;
    }
    if w.human {
        w.write_char('\n')?;
    } else {
        w.end('}')?;
    }
    Ok(())
}

impl Inventory<'_> {
    pub fn declarations(&self, w: &mut Writer) -> Result<()> {
        let listed = self.view == View::Listed;
        if w.human {
            w.write_str(if listed { "Points\n" } else { "Declarations\n" })?;
        } else {
            w.begin('[')?;
        }
        for row in self.io.declarations().filter(|r| !listed || r.listed) {
            self.declaration(w, row)?;
        }
        if !w.human {
            w.end(']')?;
        }
        Ok(())
    }

    fn declaration(&self, w: &mut Writer, row: oce_api::DeclarationView<'_>) -> Result<()> {
        let doc = self.view == View::Doc;
        let d = row.source;
        let role = row.roles;
        let dir = direction(d.direction);
        let kind = match d.value_type {
            ValueType::Real => "Real",
            ValueType::Integer => "Integer",
            ValueType::Boolean => "Boolean",
            ValueType::Enum(_) => "Enum",
            ValueType::String => "String",
        };
        let execution = match d.direction {
            Dir::In if role.required => None,
            Dir::Out if role.receipt => None,
            _ if d.value_type == ValueType::String => Some("metadata-only"),
            Dir::In => Some("unused-input"),
            Dir::Out => Some("undriven-output"),
        };
        let omission = if row.listed {
            None
        } else if self.request == "on" {
            Some("not-executable")
        } else {
            Some(self.request)
        };
        if w.human {
            write!(w, "  {dir} ")?;
            w.string(&d.iri)?;
            w.write_char(' ')?;
            if role.domain.is_none() {
                write!(w, "{kind} domain=null")?;
            } else {
                domain(w, role.domain)?;
            }
            write!(w, " listed={} driver=", row.listed)?;
            w.optional(role.driver.as_deref())?;
            writeln!(
                w,
                " execution_omission={} list_omission={}",
                execution.unwrap_or("null"),
                omission.unwrap_or("null")
            )?;
            settings(w, d.io)?;
            self.links.write(w, d, doc)?;
            if doc {
                evidence::write(w, d)?;
            }
        } else {
            w.item()?;
            w.begin('{')?;
            w.text("direction", Some(dir))?;
            w.key("domain")?;
            domain(w, role.domain)?;
            w.text("driver", role.driver.as_deref())?;
            if doc {
                w.key("evidence")?;
                evidence::write(w, d)?;
            }
            w.text("execution_omission", execution)?;
            w.key("links")?;
            self.links.write(w, d, doc)?;
            w.text("list_omission", omission)?;
            w.field("listed", &json!(row.listed))?;
            w.text("path", Some(&d.iri))?;
            w.key("settings")?;
            settings(w, d.io)?;
            w.text("type", Some(kind))?;
            w.end('}')?;
        }
        Ok(())
    }

    pub fn connectors(&self, w: &mut Writer) -> Result<()> {
        if w.human {
            w.write_str("Connectors\n")?;
        } else {
            w.begin('[')?;
        }
        for i in 0..self.io.len() {
            let p = self.io.get(i).ok_or(Failure::Inconsistent)?;
            Self::connector(w, p)?;
        }
        if !w.human {
            w.end(']')?;
        }
        Ok(())
    }

    fn connector(w: &mut Writer, p: &oce_api::PointInfo) -> Result<()> {
        let dir = match p.direction {
            PointDirection::In => "in",
            PointDirection::Out => "out",
        };
        let bucket = match p.io_class {
            IoClass::Ai => "AI",
            IoClass::Ao => "AO",
            IoClass::Di => "DI",
            IoClass::Do => "DO",
            IoClass::Ei => "EI",
            IoClass::Eo => "EO",
        };
        if w.human {
            write!(w, "  {bucket} ")?;
            w.string(&p.path)?;
            write!(w, " {dir} ")?;
            domain(w, Some(p.domain))?;
            w.write_str(" quantity=")?;
            w.optional(p.quantity.as_deref())?;
            w.write_str(" unit=")?;
            w.optional(p.unit.as_deref())?;
            w.write_str(" display_unit=")?;
            w.optional(p.display_unit.as_deref())?;
            w.write_char('\n')?;
        } else {
            w.item()?;
            w.begin('{')?;
            w.text("direction", Some(dir))?;
            w.text("display_unit", p.display_unit.as_deref())?;
            w.key("domain")?;
            domain(w, Some(p.domain))?;
            w.text("path", Some(&p.path))?;
            w.text("quantity", p.quantity.as_deref())?;
            w.text("signal_class", Some(bucket))?;
            w.text("unit", p.unit.as_deref())?;
            w.end('}')?;
        }
        Ok(())
    }

    pub fn keys(&self, w: &mut Writer) -> Result<()> {
        let declarations: BTreeSet<&str> = self
            .io
            .declarations()
            .map(|r| r.source.iri.as_ref())
            .collect();
        if w.human {
            w.write_str("Keys\n")?;
        } else {
            w.begin('[')?;
        }
        for (path, r) in self.io.keys() {
            let declaration = declarations.contains(path);
            let dir = r.direction.map(direction);
            if w.human {
                w.write_str("  ")?;
                w.string(path)?;
                write!(
                    w,
                    " declaration={declaration} connector={} direction={} required={} receipt={} diagnostic_output={} driver=",
                    r.connector,
                    dir.unwrap_or("null"),
                    r.required,
                    r.receipt,
                    r.diagnostic_output
                )?;
                w.optional(r.driver.as_deref())?;
                w.write_char(' ')?;
                domain(w, r.domain)?;
                w.write_char('\n')?;
            } else {
                w.item()?;
                w.begin('{')?;
                w.field("connector", &json!(r.connector))?;
                w.field("declaration", &json!(declaration))?;
                w.field("diagnostic_output", &json!(r.diagnostic_output))?;
                w.text("direction", dir)?;
                w.key("domain")?;
                domain(w, r.domain)?;
                w.text("driver", r.driver.as_deref())?;
                w.text("path", Some(path))?;
                w.field("receipt", &json!(r.receipt))?;
                w.field("required", &json!(r.required))?;
                w.end('}')?;
            }
        }
        if !w.human {
            w.end(']')?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::inventory::{Report, product};
    use oce_api::{Engine, EnumClassId, KeyRoles, PointValueType};

    #[test]
    fn metadata_only_and_enumerated_rows_preserve_native_types() {
        // Current CXF rejects String ports and direct Enum wires; registered
        // block signatures have no Enum signals. Exercise the row writers on
        // facade views with these fields supplied at the rendering boundary.
        let mut engine = Engine::new();
        let mut graph: Value = serde_json::from_slice(include_bytes!(
            "../../../../../oce-api/tests/fixtures/content_id/pass_through.jsonld"
        ))
        .unwrap();
        graph["@graph"][0]["S231:hasInput"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":"urn:unused"}));
        graph["@graph"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":"urn:unused","@type":"S231:RealInput"}));
        let (load, edition) = engine
            .load_cxf(&serde_json::to_vec(&graph).unwrap())
            .unwrap();
        let mut inv = Inventory::new(
            &engine,
            &load,
            &edition.model.inventory.unwrap(),
            engine.content_id().unwrap().to_string(),
            View::All,
        )
        .unwrap();
        let mut row = inv
            .io
            .declarations()
            .find(|d| d.source.iri.as_ref() == "urn:unused")
            .unwrap();
        let mut source = row.source.clone();
        source.value_type = ValueType::String;
        row.source = &source;
        let roles = KeyRoles::default();
        row.roles = &roles;
        let mut human = Writer::new(true, 4096);
        inv.declaration(&mut human, row).unwrap();
        let line = human.finish().unwrap();
        assert!(line.contains(
            " String domain=null listed=false driver=null execution_omission=metadata-only"
        ));
        let mut json = Writer::new(false, 4096);
        json.begin('[').unwrap();
        inv.declaration(&mut json, row).unwrap();
        json.end(']').unwrap();
        let data: Value = serde_json::from_str(&json.finish().unwrap()).unwrap();
        assert_eq!(data[0]["type"], "String");
        assert_eq!(data[0].get("domain"), Some(&Value::Null));
        let class = EnumClassId::SIMPLE_CONTROLLER;
        for (direction, bucket, label) in [
            (PointDirection::In, IoClass::Ei, "EI"),
            (PointDirection::Out, IoClass::Eo, "EO"),
        ] {
            let mut p = inv.io.get(0).unwrap().clone();
            p.io_class = bucket;
            p.direction = direction;
            p.value_type = PointValueType::Enum(class);
            p.domain = SignalDomain::Enumeration { class, last: 4 };
            let mut w = Writer::new(false, 4096);
            w.begin('[').unwrap();
            Inventory::connector(&mut w, &p).unwrap();
            w.end(']').unwrap();
            let rows: Value = serde_json::from_str(&w.finish().unwrap()).unwrap();
            assert_eq!(rows[0]["signal_class"], label);
            assert_eq!(
                rows[0]["domain"],
                json!({"kind":"Enum","class":"CDL.Types.SimpleController","min":1,"max":4})
            );
            let mut w = Writer::new(true, 4096);
            Inventory::connector(&mut w, &p).unwrap();
            assert!(w.finish().unwrap().starts_with(&format!("  {label} ")));
        }
        inv.summary.enumerated_inputs = 1;
        inv.summary.enumerated_outputs = 2;
        inv.view = View::Listed;
        for json in [true, false] {
            let mut report = Report::new("points", Some("-".into()));
            report.set("form", json!("cxf"));
            let out = product(report, Some(&inv), json, false, 4096)
                .unwrap()
                .document
                .unwrap();
            if json {
                let r: Value = serde_json::from_slice(&out).unwrap();
                assert_eq!(r["counts"]["signal_classes"]["EI"], 1);
                assert_eq!(r["counts"]["signal_classes"]["EO"], 2);
            } else {
                assert!(String::from_utf8(out).unwrap().contains("EI 1 EO 2"));
            }
        }
    }
}
