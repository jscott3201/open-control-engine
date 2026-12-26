//! Project whole source claims and check independent obligations for each hit.
use super::{site::*, wire::*, *};
use oce_api::semantic::{Claim, Projection};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Score {
    Rejected,
    Unknown,
    Proven,
}
use Score::*;
pub struct Choice {
    pub point: S,
    pub local: Score,
    pub joint: Score,
    pub recipe: Option<S>,
}
pub struct Work {
    pub row: Row,
    /// Nothing to search: a gap, no candidate, or an input that the host provides.
    pub blocked: bool,
    pub choices: Vec<Choice>,
}
pub type Codes = Set<&'static str>;
pub fn score(code: &str) -> Score {
    if code.starts_with("wrong-") {
        Rejected
    } else {
        Unknown
    }
}
fn claim(c: &Claim) -> Json {
    match c {
        Claim::Text(x) => json!({"kind":"text","value":x}),
        Claim::Scope(x) => json!({"kind":"scope","value":x}),
        Claim::Component(x, r) => json!({"kind":"component","component":x,"relation":r}),
        Claim::Role(n, b) => json!({"kind":"role","name":n,"binds":b}),
        Claim::Function(n, i) => json!({"kind":"function","function":n,"inputs":i}),
        Claim::Computation(n, i) => json!({"kind":"computation","computation":n,"inputs":i}),
        _ => Json::Null,
    }
}
pub fn effective<'a>(p: &'a Projection, key: &str) -> Option<&'a Claim> {
    let e = p.get(key)?;
    Some(&e.sources[e.effective?].claim)
}
pub fn text<'a>(p: &'a Projection, key: &str) -> Option<&'a str> {
    match effective(p, key) {
        Some(Claim::Text(v)) => Some(v),
        _ => None,
    }
}
fn claims(u: &Use, p: &Projection, provided: bool, row: &mut Row) {
    let absent = !p.contains_key("class");
    if absent {
        row.reasons.insert(("no-confirmed-mapping", None));
    }
    for f in FIELDS {
        let Some(e) = p.get(f) else {
            row.claims.push(json!([f, null, null, []]));
            // A provided input needs its derivation, whether or not the use lists it.
            let required = provided && f == "derivation" || u.fields.iter().any(|x| &**x == f);
            if !absent && required {
                row.reasons.insert(("missing-claim", None));
            }
            continue;
        };
        let origins: Vec<_> = e
            .sources
            .iter()
            .enumerate()
            .map(|(i, s)| json!([i, s.ordinal, s.provisional, claim(&s.claim)]))
            .collect();
        row.claims.push(json!([
            f,
            e.effective,
            e.effective.map(|i| e.sources[i].ordinal),
            origins
        ]));
        if absent {
            continue;
        }
        if e.conflict {
            row.reasons.insert(("claim-conflict", None));
        } else if e.effective.is_none() {
            for s in &e.sources {
                row.reasons.insert((
                    if s.provisional.is_some() {
                        "provisional"
                    } else {
                        "unspecified"
                    },
                    None,
                ));
            }
        } else if e.tentative_disagreement {
            row.reasons.insert(("tentative-dissent", None));
        }
    }
}
pub struct Native<'a> {
    pub domain: Domain,
    pub quantity: Option<&'a str>,
    pub unit: Option<&'a str>,
    pub projection: &'a Projection,
}
fn requirements(u: &Use, n: &Native, row: &mut Row) -> Engineering {
    let mut req = u.engineering.clone();
    if matches!(n.domain, Domain::Real { .. }) {
        if req.0.is_none() || u.quantity_refs.is_empty() {
            row.reasons.insert(("missing-quantity-requirement", None));
        }
        if req.1.is_none() || u.scale_refs.is_empty() {
            row.reasons.insert(("missing-scale-requirement", None));
        }
    }
    for (slot, v) in [
        (&mut req.0, n.quantity),
        (&mut req.1, n.unit),
        (&mut req.2, text(n.projection, "unit")),
    ] {
        merge(slot, v, row)
    }
    merge(&mut req.1, text(n.projection, "sourceUnit"), row);
    req
}
fn merge(slot: &mut Option<S>, v: Option<&str>, row: &mut Row) {
    if let Some(v) = v {
        if slot.as_deref().is_some_and(|x| x != v) {
            row.reasons.insert(("fact-conflict", None));
        } else {
            *slot = Some(v.into())
        }
    }
}
fn delivery(site: &Site, x: &S, expected: &Domain, req: &Engineering, c: &mut Codes) {
    let Some(ds) = site.domains.get(x) else {
        c.insert("missing-kind");
        return;
    };
    let (_, _, d, e) = ds[0];
    if ds.iter().any(|a| a.2 != *d || a.3 != *e) {
        c.insert("fact-conflict");
        return;
    }
    let bounds = match (expected, d) {
        (Domain::Boolean {}, Domain::Boolean {}) => true,
        (Domain::Real { min: a, max: b }, Domain::Real { min: x, max: y }) => {
            a.as_ref()
                .is_none_or(|a| x.as_ref().is_some_and(|v| v.value >= a.value))
                && b.as_ref()
                    .is_none_or(|b| y.as_ref().is_some_and(|v| v.value <= b.value))
        }
        (Domain::Integer { min: a, max: b }, Domain::Integer { min: x, max: y }) => {
            let lo = x.parse::<i64>().unwrap();
            let hi = y.parse::<i64>().unwrap();
            let mut ok = lo >= a.parse().unwrap() && hi <= b.parse().unwrap();
            if let Some((_, items)) = &req.3 {
                let count = items.iter().filter(|v| v.0 >= lo && v.0 <= hi).count();
                ok &= i128::from(hi) - i128::from(lo) + 1 == count as i128;
            }
            ok
        }
        (
            Domain::Enum {
                class: a,
                min: b,
                max: d,
            },
            Domain::Enum {
                class: x,
                min: y,
                max: z,
            },
        ) => {
            if a != x {
                c.insert("wrong-enum");
            }
            b == y && d == z
        }
        _ => {
            c.insert("wrong-kind");
            return;
        }
    };
    if !bounds {
        c.insert("wrong-bounds");
    }
    for (a, b, missing, wrong) in [
        (&req.0, &e.0, "missing-quantity", "wrong-quantity"),
        (&req.1, &e.1, "missing-scale", "wrong-scale"),
        (&req.2, &e.2, "missing-scale", "wrong-scale"),
    ] {
        if a.is_some() && a != b {
            c.insert(if b.is_some() { wrong } else { missing });
        }
    }
    if req.3.is_some() && req.3 != e.3 {
        c.insert(if e.3.is_none() {
            "missing-enum"
        } else {
            "wrong-enum"
        });
    }
}
fn equipment(site: &mut Site, n: &S, t: &str, w: &mut Witness, c: &mut Codes) -> Result<()> {
    let checked = w.equipment.entry(n.clone()).or_default();
    let verdict = if let Some(&v) = checked.get(t) {
        v
    } else {
        let v = site
            .equipment
            .check(links(&site.types, n), t, &mut w.facts)?;
        checked.insert(t.into(), v);
        v
    };
    match verdict {
        Some(true) => (),
        Some(false) => {
            c.insert("wrong-equipment");
        }
        None => {
            c.insert("missing-equipment");
        }
    }
    Ok(())
}
fn location(
    site: &mut Site,
    u: &Use,
    p: &Projection,
    x: &S,
    w: &mut Witness,
    c: &mut Codes,
) -> Result<()> {
    let sel = effective(p, "selector");
    let anchor = u.anchor.as_ref().map(|a| site.scopes[a].clone());
    let serving = matches!(sel,Some(Claim::Component(_,r)) if r=="serving equipment");
    let part = matches!(sel,Some(Claim::Component(_,r)) if r=="part");
    if let Some(t) = text(p, "equipment") {
        if let Some(k) = &u.context {
            let n = site.scopes[k].1.clone();
            equipment(site, &n, t, w, c)?;
        } else {
            c.insert("missing-scope");
        }
    }
    if !serving && anchor.is_none() || serving && u.served.is_none() {
        c.insert("missing-scope");
    }
    if let (Some(Claim::Scope(kind)), Some((k, _))) = (sel, &anchor)
        && kind != &**k
    {
        c.insert("wrong-scope");
    }
    if matches!(sel, Some(Claim::Role(..))) && !site.roles.contains(&u.input) {
        c.insert("missing-role");
    }
    let owners: Vec<_> = if effective(p, "derivation").is_some() {
        let Some(d) = site.recipes.get(x) else {
            return Ok(());
        };
        vec![site.scopes[&d.scope].1.clone()]
    } else {
        links(&site.owners, x).iter().map(|a| a.0.clone()).collect()
    };
    if owners.is_empty() {
        c.insert("missing-ownership");
        return Ok(());
    }
    let mut best = Rejected;
    let mut why = Codes::new();
    for owner in owners {
        let mut path = Codes::new();
        if !serving && let Some((_, a)) = &anchor {
            if part {
                let parents = links(&site.parents, &owner);
                if !parents.iter().any(|v| &v.0 == a) {
                    path.insert(if parents.is_empty() {
                        "missing-ownership"
                    } else {
                        "wrong-scope"
                    });
                }
            } else if &owner != a {
                path.insert("wrong-scope");
            }
        }
        if let Some(Claim::Component(t, _)) = sel {
            equipment(site, &owner, t, w, &mut path)?;
        }
        let server = if part {
            anchor.as_ref().map(|a| &a.1)
        } else {
            Some(&owner)
        };
        if let (Some(n), Some(k)) = (server, &u.served)
            && let Some(reason) = site.service(n, k, w)
        {
            path.insert(reason);
        }
        let rank = path.iter().map(|s| score(s)).min().unwrap_or(Proven);
        if rank > best {
            why.clear();
            best = rank
        }
        if rank == best {
            why.extend(path)
        }
    }
    c.extend(why);
    Ok(())
}
fn prepare(u: &Use, n: &Native, provided: bool) -> (Row, Engineering, bool) {
    let p = n.projection;
    let mut row = Row {
        input: u.input.clone(),
        candidates: vec![],
        leads: vec![],
        decision: "insufficient",
        selected: None,
        claims: vec![],
        reasons: Set::new(),
        facts: Arc::default(),
        sources: Arc::default(),
    };
    claims(u, p, provided, &mut row);
    let gap = |row: &Row| row.reasons.iter().any(|r| r.0 != "tentative-dissent");
    let req = if !gap(&row) {
        requirements(u, n, &mut row)
    } else {
        u.engineering.clone()
    };
    let blocked = gap(&row);
    (row, req, blocked)
}

fn candidate(
    site: &mut Site,
    u: &Use,
    n: &Native,
    req: &Engineering,
    x: &S,
    w: &mut Witness,
) -> Result<(Codes, Option<S>)> {
    let p = n.projection;
    let mut codes = Codes::new();
    let types = links(&site.types, x);
    let mut recipe = None;
    let class = text(p, "class");
    if !types.iter().any(|(t, _)| Some(&**t) == class) {
        codes.insert(if types.is_empty() {
            "missing-class"
        } else {
            "wrong-class"
        });
    } else {
        location(site, u, p, x, w, &mut codes)?;
        delivery(site, x, &n.domain, req, &mut codes);
        if let Some(d) = effective(p, "derivation") {
            recipe = recipe::check(site, u, x, d, &mut codes);
        }
    }
    Ok((codes, recipe))
}

// After report overflow only cardinalities matter. Admitted proposal lists
// and exact type triples are unique; a blocked use never needs review leads.
pub fn count(site: &Site, u: &Use, n: &Native) -> usize {
    if let Some(ps) = site.proposals.get(&u.input) {
        return ps.len();
    }
    text(n.projection, "class").map_or(0, |t| site.instances.get(t).map_or(0, Vec::len))
}
pub fn blocked(site: &Site, u: &Use, n: &Native) -> bool {
    site.provided.contains_key(&u.input) || count(site, u, n) == 0 || prepare(u, n, false).2
}
pub fn survivors(site: &mut Site, u: &Use, n: &Native) -> Result<usize> {
    let (_, req, _) = prepare(u, n, false);
    let mut witness = Witness::default();
    let mut surviving = 0;
    let total = count(site, u, n);
    for i in 0..total {
        let x = if let Some(ps) = site.proposals.get(&u.input) {
            ps[i].clone()
        } else {
            let class = text(n.projection, "class").ok_or(invalid("mismatch"))?;
            site.instances[class][i].0.clone()
        };
        let (codes, _) = candidate(site, u, n, &req, &x, &mut witness)?;
        surviving += usize::from(!codes.iter().any(|code| score(code) == Rejected));
    }
    Ok(surviving)
}

pub fn evaluate(
    site: &mut Site,
    u: &Use,
    n: &Native,
    w: &mut Witness,
    budget: &mut usize,
) -> Result<Work> {
    let p = n.projection;
    let provided = site.provided.get(&u.input).copied();
    let (mut row, req, mut blocked) = prepare(u, n, provided.is_some());
    w.cite(&u.id, &u.sources);
    if let Some(m) = site.by_input.get(&u.input) {
        w.cite(&m.id, &m.sources)
    }
    w.facts.extend(
        [&u.context, &u.anchor, &u.served]
            .into_iter()
            .flatten()
            .cloned(),
    );
    if let Some(k) = &u.context {
        ids(&mut w.facts, links(&site.types, &site.scopes[k].1));
    }
    // No constraint names this input and it has no choices, so its row is final here.
    if let Some(d) = provided {
        w.cite(&d.id, &d.sources);
        if !blocked {
            provided::decide(site, p, d, &mut row, w)?;
        }
        return Ok(Work {
            row,
            blocked: true,
            choices: vec![],
        });
    }
    let class = text(p, "class");
    let mut hits = Set::new();
    if let Some(ps) = site.proposals.get(&u.input) {
        hits.extend(ps.iter().cloned())
    } else if let Some(e) = p.get("class") {
        for s in &e.sources {
            if let Claim::Text(t) = &s.claim
                && class.is_none_or(|v| v == t)
                && let Some(xs) = site.instances.get(t.as_str())
            {
                hits.extend(xs.iter().map(|v| v.0.clone()));
            }
        }
    }
    if !blocked && hits.is_empty() {
        row.reasons.insert(("no-candidate", None));
        blocked = true;
    }
    let part = p.get("selector").is_some_and(|e| {
        e.sources
            .iter()
            .any(|s| matches!(&s.claim,Claim::Component(_,r) if r=="part"))
    });
    let mut choices = vec![];
    for x in hits {
        *budget = budget.checked_sub(x.len() + 8).ok_or(LARGE)?;
        site.witness(u, &x, part, w);
        // Each witness consumes at least indentation, quotes and LF per row.
        if w.facts.len().saturating_mul(w.rows).saturating_mul(10) > *budget {
            return Err(LARGE);
        }
        if class.is_some() {
            row.candidates.push(x.clone())
        } else {
            row.leads.push(x.clone())
        }
        if blocked {
            if p.contains_key("class")
                && p.contains_key("derivation")
                && !site.recipes.contains_key(&x)
            {
                row.reasons.insert(("missing-derivation", Some(x)));
            }
            continue;
        }
        let (codes, recipe) = candidate(site, u, n, &req, &x, w)?;
        let local = codes.iter().map(|v| score(v)).min().unwrap_or(Proven);
        *budget = budget
            .checked_sub(codes.len() * (x.len() + 20))
            .ok_or(LARGE)?;
        row.reasons
            .extend(codes.into_iter().map(|v| (v, Some(x.clone()))));
        choices.push(Choice {
            point: x,
            local,
            joint: Rejected,
            recipe,
        });
    }
    Ok(Work {
        row,
        blocked,
        choices,
    })
}
