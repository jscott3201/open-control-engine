//! Retain every decoded member until shape checks finish. A duplicate is
//! never admitted, but an invalid occurrence must still win over duplicate.
use super::*;
use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use std::{cell::Cell, fmt};

// Internally each object value is an array of its occurrences. Arrays and
// primitives otherwise keep their JSON shape. The only extra storage is
// proportional to the members, not the product of their multiplicities.
#[derive(Clone, Copy)]
struct Members<'a>(&'a Cell<bool>);
impl<'de> DeserializeSeed<'de> for Members<'_> {
    type Value = Json;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> std::result::Result<Json, D::Error> {
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Members<'_> {
    type Value = Json;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_bool<E>(self, v: bool) -> std::result::Result<Json, E> {
        Ok(v.into())
    }
    fn visit_str<E>(self, v: &str) -> std::result::Result<Json, E> {
        Ok(v.into())
    }
    fn visit_unit<E>(self) -> std::result::Result<Json, E> {
        Ok(Json::Null)
    }
    fn visit_i64<E>(self, v: i64) -> std::result::Result<Json, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Json, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> std::result::Result<Json, E> {
        Ok(v.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Json, A::Error> {
        let mut items = vec![];
        while let Some(v) = seq.next_element_seed(self)? {
            items.push(v);
        }
        Ok(Json::Array(items))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Json, A::Error> {
        let mut obj = serde_json::Map::new();
        while let Some(k) = map.next_key::<String>()? {
            let values = obj.entry(k).or_insert_with(|| Json::Array(vec![]));
            let items = values
                .as_array_mut()
                .ok_or_else(|| serde::de::Error::custom("invalid member list"))?;
            if !items.is_empty() {
                self.0.set(true);
            }
            items.push(map.next_value_seed(self)?);
        }
        Ok(Json::Object(obj))
    }
}

const BAD: Error = Error {
    code: "invalid-request",
    detail: "malformed",
};
type Object = serde_json::Map<String, Json>;
fn document(bytes: &[u8], c: &mut Checks) -> Result<Object> {
    let dup = Cell::new(false);
    let mut parser = serde_json::Deserializer::from_slice(bytes);
    let value = Members(&dup).deserialize(&mut parser).map_err(|_| BAD)?;
    parser.end().map_err(|_| BAD)?;
    c.dup |= dup.get();
    object(value)
}
fn object(value: Json) -> Result<Object> {
    if let Json::Object(m) = value {
        Ok(m)
    } else {
        Err(BAD)
    }
}
fn array(value: Json) -> Result<Vec<Json>> {
    if let Json::Array(a) = value {
        Ok(a)
    } else {
        Err(BAD)
    }
}
fn take(obj: &mut Object, key: &str) -> Result<Vec<Json>> {
    array(obj.remove(key).ok_or(BAD)?)
}
fn scalar(obj: &mut Object, key: &str, valid: impl Fn(&str) -> bool) -> Result<S> {
    let mut values = take(obj, key)?;
    if values.iter().any(|v| !v.as_str().is_some_and(&valid)) {
        return Err(BAD);
    }
    typed(values.pop().ok_or(BAD)?)
}
// Concatenate repeated tables for typed row and reference validation. Every
// occurrence must independently be an array, even an empty one.
fn table(obj: &mut Object, key: &str) -> Result<Vec<Json>> {
    let mut rows = vec![];
    for v in take(obj, key)? {
        rows.extend(array(v)?);
    }
    Ok(rows)
}
fn real(value: &Json, c: &mut Checks) -> Result<Option<f64>> {
    if value.is_null() {
        return Ok(None);
    }
    let mut obj = object(value.clone())?;
    let mut nums = take(&mut obj, "value")?;
    let value = nums.pop().and_then(|n| n.as_f64()).ok_or(BAD)?;
    if nums
        .iter()
        .any(|v| v.as_f64().map(f64::to_bits) != Some(value.to_bits()))
    {
        return Err(BAD);
    }
    // Every spelling of bits must attest the same exact number.
    let encoded = format!("{:016x}", value.to_bits());
    scalar(&mut obj, "bits", |s| s == encoded)?;
    c.unknown |= !obj.is_empty();
    Ok(Some(value))
}
fn bounds<T: PartialOrd>(
    obj: &mut Object,
    mut parse: impl FnMut(&Json) -> Result<Option<T>>,
) -> Result<(Option<T>, Option<T>)> {
    // Comparing the greatest lower bound to the least upper bound checks
    // every possible pair without reconstructing alternative documents.
    let mut extreme = |key, lower| -> Result<Option<T>> {
        let mut result = None;
        for v in take(obj, key)? {
            if let Some(x) = parse(&v)?
                && result
                    .as_ref()
                    .is_none_or(|prior| if lower { x > *prior } else { x < *prior })
            {
                result = Some(x);
            }
        }
        Ok(result)
    };
    let lo = extreme("min", true)?;
    let hi = extreme("max", false)?;
    if matches!((&lo,&hi),(Some(a),Some(b)) if a>b) {
        return Err(BAD);
    }
    Ok((lo, hi))
}
fn domain(mut obj: Object, c: &mut Checks) -> Result<Domain> {
    let mut tags = Set::new();
    for tag in take(&mut obj, "kind")? {
        match tag.as_str().ok_or(BAD)? {
            name @ ("Real" | "Integer" | "Enum" | "Boolean") => {
                tags.insert(name.to_owned());
            }
            _ => c.unknown = true,
        }
    }
    let mut domain = Domain::Boolean {};
    // At most four recognized tags, irrespective of duplicate count.
    for tag in tags {
        let mut fields = obj.clone();
        domain = match tag.as_str() {
            "Real" => {
                let (lo, hi) = bounds(&mut fields, |v| real(v, c))?;
                let endpoint = |value: f64| Real {
                    bits: format!("{:016x}", value.to_bits()).into(),
                    value,
                };
                Domain::Real {
                    min: lo.map(endpoint),
                    max: hi.map(endpoint),
                }
            }
            "Enum" => {
                let class = scalar(&mut fields, "class", |s| !s.is_empty())?;
                let (min, max) = bounds(&mut fields, |v| Ok(Some(v.as_i64().ok_or(BAD)?)))?;
                Domain::Enum {
                    class,
                    min: min.ok_or(BAD)?,
                    max: max.ok_or(BAD)?,
                }
            }
            "Integer" => {
                let (min, max) = bounds(&mut fields, |v| {
                    let s = v.as_str().ok_or(BAD)?;
                    let i = s.parse::<i64>().map_err(|_| BAD)?;
                    if i.to_string() != s {
                        return Err(BAD);
                    }
                    Ok(Some(i))
                })?;
                Domain::Integer {
                    min: min.ok_or(BAD)?.to_string().into(),
                    max: max.ok_or(BAD)?.to_string().into(),
                }
            }
            _ => Domain::Boolean {},
        };
        c.unknown |= !fields.is_empty();
    }
    Ok(domain)
}

fn typed<T: serde::de::DeserializeOwned>(value: Json) -> Result<T> {
    serde_json::from_value(value).map_err(|_| BAD)
}
fn rows<T: serde::de::DeserializeOwned>(
    h: &mut Object,
    key: &str,
    into: &mut Vec<T>,
) -> Result<()> {
    for row in table(h, key)? {
        if !row.is_array() {
            return Err(BAD);
        }
        into.push(typed(row)?);
    }
    Ok(())
}
fn host(values: Vec<Json>, c: &mut Checks) -> Result<Host> {
    let mut merged = Host::default();
    for v in values {
        let mut h = object(v)?;
        rows(&mut h, "scope", &mut merged.scope)?;
        rows(&mut h, "uses", &mut merged.uses)?;
        rows(&mut h, "constraints", &mut merged.constraints)?;
        rows(&mut h, "pairings", &mut merged.pairings)?;
        rows(&mut h, "service", &mut merged.service)?;
        rows(&mut h, "populations", &mut merged.populations)?;
        rows(&mut h, "feedback", &mut merged.feedback)?;
        rows(&mut h, "methods", &mut merged.methods)?;
        rows(&mut h, "derivations", &mut merged.derivations)?;
        for row in table(&mut h, "domains")? {
            let [id, point, d, eng]: [Json; 4] = array(row)?.try_into().map_err(|_| BAD)?;
            merged.domains.push((
                typed(id)?,
                typed(point)?,
                domain(object(d)?, c)?,
                typed(eng)?,
            ));
        }
        c.unknown |= !h.is_empty();
    }
    Ok(merged)
}
pub(super) fn read(bytes: &[u8], index: &[u8], c: &mut Checks) -> Result<(Request, Index)> {
    let mut r = document(bytes, c)?;
    // Keep the structural byte limit ahead of malformed IRI syntax even
    // when the long spelling is not the retained member.
    let mut roots = take(&mut r, "root")?;
    for root in &roots {
        let s = root.as_str().ok_or(BAD)?;
        c.long |= s.len() > 1024;
        c.malformed |= !iri::absolute(s);
    }
    let request = Request {
        schema: scalar(&mut r, "schema", |_| true)?,
        bundle: scalar(&mut r, "bundle", |s| !s.is_empty())?,
        scenario: scalar(&mut r, "scenario", |s| !s.is_empty())?,
        root: typed(roots.pop().ok_or(BAD)?)?,
        cxf_sha256: scalar(&mut r, "cxf_sha256", |s| hex(s, 64))?,
        index_sha256: scalar(&mut r, "index_sha256", |s| hex(s, 64))?,
        sources: typed(Json::Array(table(&mut r, "sources")?))?,
        triples: typed(Json::Array(table(&mut r, "triples")?))?,
        proposals: typed(Json::Array(table(&mut r, "proposals")?))?,
        host: host(take(&mut r, "host")?, c)?,
    };
    c.unknown |= !r.is_empty();
    let mut i = document(index, c)?;
    let idx = Index {
        schema: scalar(&mut i, "schema", |_| true)?,
        brick_sha256: scalar(&mut i, "brick_sha256", |s| hex(s, 64))?,
        oco_sha256: scalar(&mut i, "oco_sha256", |s| hex(s, 64))?,
        edges: typed(Json::Array(table(&mut i, "edges")?))?,
    };
    c.unknown |= !i.is_empty();
    Ok((request, idx))
}
