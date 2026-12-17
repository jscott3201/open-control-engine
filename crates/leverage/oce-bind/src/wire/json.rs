//! Check the object layer before typed tuple decoding. Remember unknown fields
//! rather than letting field order choose between duplicate, unknown and malformed.
use super::*;

// Every colon outside a string in valid JSON denotes one object member. A map
// loses at least one such member iff some decoded key was repeated. Count before
// removing unknown fields, including keys written using Unicode escapes.
fn duplicate(bytes: &[u8], v: &Json) -> bool {
    let mut quoted = false;
    let mut escaped = false;
    let mut count = 0;
    for &b in bytes {
        if escaped {
            escaped = false;
            continue;
        }
        match b {
            b'\\' => escaped = true,
            b'"' => quoted = !quoted,
            b':' if !quoted => count += 1,
            _ => (),
        }
    }
    fn members(v: &Json) -> usize {
        match v {
            Json::Array(a) => a.iter().map(members).sum(),
            Json::Object(m) => m.len() + m.values().map(members).sum::<usize>(),
            _ => 0,
        }
    }
    count != members(v)
}
fn object(v: &mut Json, keys: &[&str], c: &mut Checks) -> Result<()> {
    let m = v.as_object_mut().ok_or(invalid("malformed"))?;
    let original = m.len();
    m.retain(|k, _| keys.contains(&k.as_str()));
    c.unknown |= original != m.len();
    Ok(())
}
fn document(bytes: &[u8], c: &mut Checks) -> Result<Json> {
    let v: Json = serde_json::from_slice(bytes).map_err(|_| invalid("malformed"))?;
    c.dup |= duplicate(bytes, &v);
    Ok(v)
}
pub(super) fn read(bytes: &[u8], index: &[u8], c: &mut Checks) -> Result<(Request, Index)> {
    let mut r = document(bytes, c)?;
    object(
        &mut r,
        &[
            "schema",
            "bundle",
            "scenario",
            "root",
            "cxf_sha256",
            "index_sha256",
            "sources",
            "host",
            "proposals",
            "triples",
        ],
        c,
    )?;
    let h = r.get_mut("host").ok_or(invalid("malformed"))?;
    object(
        h,
        &[
            "scope",
            "uses",
            "domains",
            "constraints",
            "pairings",
            "service",
            "populations",
            "feedback",
            "methods",
            "derivations",
        ],
        c,
    )?;
    for array in ["uses", "methods", "derivations", "constraints"] {
        if h[array]
            .as_array()
            .is_none_or(|rows| rows.iter().any(|row| !row.is_array()))
        {
            return Err(invalid("malformed"));
        }
    }
    for row in h
        .get_mut("domains")
        .and_then(Json::as_array_mut)
        .ok_or(invalid("malformed"))?
    {
        let d = row.get_mut(2).ok_or(invalid("malformed"))?;
        match d["kind"].as_str() {
            Some("Real") => {
                object(d, &["kind", "min", "max"], c)?;
                for key in ["min", "max"] {
                    if !d[key].is_null() {
                        object(&mut d[key], &["bits", "value"], c)?
                    }
                }
            }
            Some("Integer") => object(d, &["kind", "min", "max"], c)?,
            Some("Boolean") => object(d, &["kind"], c)?,
            Some("Enum") => object(d, &["kind", "min", "max", "class"], c)?,
            Some(_) => {
                c.unknown = true;
                *d = json!({"kind":"Boolean"});
            }
            None => return Err(invalid("malformed")),
        }
    }
    let r = serde_json::from_value(r).map_err(|_| invalid("malformed"))?;
    let mut idx = document(index, c)?;
    object(
        &mut idx,
        &["schema", "brick_sha256", "oco_sha256", "edges"],
        c,
    )?;
    let idx = serde_json::from_value(idx).map_err(|_| invalid("malformed"))?;
    Ok((r, idx))
}
