//! Connected components and exact depth-first extension counts. Never materialize a product.
use super::{
    local::{self, Native, Score::*, Work},
    site::{Site, Witness},
    wire::*,
    *,
};
use oce_api::{
    SignalDomain,
    semantic::{Dir, Projection},
};
fn native(domain: SignalDomain) -> Result<Domain> {
    let real = |bits| Real {
        value: f64::from_bits(bits),
        bits: format!("{bits:016x}").into(),
    };
    Ok(match domain {
        SignalDomain::Boolean => Domain::Boolean {},
        SignalDomain::Integer { min, max } => Domain::Integer {
            min: min.to_string().into(),
            max: max.to_string().into(),
        },
        SignalDomain::Real { min, max } => Domain::Real {
            min: min.map(real),
            max: max.map(real),
        },
        SignalDomain::Enumeration { class, last } => Domain::Enum {
            class: oce_api::enumeration_class_path(class)
                .ok_or(invalid("mismatch"))?
                .into(),
            min: 1,
            max: last as i64,
        },
    })
}
pub fn solve(engine: &Engine, r: &Request, site: &mut Site) -> Result<Vec<Row>> {
    let io = engine.io();
    let top = engine.topology();
    let graph: Map<_, _> = top.boundary_inputs.iter().map(|v| (&*v.path, v)).collect();
    let declarations: Map<_, _> = engine
        .semantic_interface()
        .ok_or(invalid("mismatch"))?
        .declarations
        .iter()
        .filter(|d| d.direction == Dir::In)
        .map(|d| (&*d.iri, &d.projection))
        .collect();
    let empty = Projection::default();
    let mut defs = Map::new();
    for input in io.required_inputs() {
        let path = input.path.as_str();
        let role = io
            .roles(path)
            .filter(|v| v.required)
            .ok_or(invalid("mismatch"))?;
        let g = graph.get(path);
        defs.insert(
            path,
            Native {
                domain: native(role.domain.ok_or(invalid("mismatch"))?)?,
                quantity: g.and_then(|d| d.quantity.as_deref()),
                unit: g.and_then(|d| d.unit.as_deref()),
                projection: declarations.get(path).copied().unwrap_or(&empty),
            },
        );
    }
    components(r, site, defs)
}
fn components(r: &Request, site: &mut Site, defs: Map<&str, Native>) -> Result<Vec<Row>> {
    let mut uses: Map<_, _> = r.host.uses.iter().map(|u| (u.input.clone(), u)).collect();
    let mut by_input: Map<S, Vec<usize>> = Map::new();
    for (i, q) in r.host.constraints.iter().enumerate() {
        for k in &q.inputs {
            by_input.entry(k.clone()).or_default().push(i)
        }
    }
    let mut budget = MAX_REPORT;
    let mut charged = 0;
    let mut rows = vec![];
    let mut overflow = false;
    while let Some((first, _)) = uses.first_key_value() {
        let mut pending = vec![first.clone()];
        let mut members = Map::new();
        let mut rules = Set::new();
        while let Some(k) = pending.pop() {
            if let Some(u) = uses.remove(&k) {
                members.insert(k.clone(), u);
                for &i in by_input.get(&k).into_iter().flatten() {
                    if rules.insert(i) {
                        pending.extend(r.host.constraints[i].inputs.iter().cloned())
                    }
                }
            }
        }
        let mut witness = Witness::default();
        witness.rows = members.len();
        // Every member contributes its own distinct use ID, emitted on every
        // row. This lower bound applies before building the first hit set.
        overflow |= witness.rows.saturating_mul(witness.rows).saturating_mul(10) > budget;
        let mut work = vec![];
        let mut offsets = Map::new();
        if !overflow {
            for (k, u) in &members {
                offsets.insert(k.clone(), work.len());
                let n = defs.get(&**k).ok_or(invalid("dangling"))?;
                match local::evaluate(site, u, n, &mut witness, &mut budget) {
                    Ok(v) => work.push(v),
                    Err(LARGE) => {
                        overflow = true;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        if overflow {
            // No extensions have been charged for this component yet.
            // Drop any partial output, then account from its first input.
            rows.clear();
            drop(work);
            drop(witness);
            account(site, &members, &defs, &mut charged)?;
            continue;
        }
        let mut tests = vec![];
        for i in rules {
            let q = &r.host.constraints[i];
            witness.cite(&q.id, &q.sources);
            witness.facts.insert(q.scope.clone());
            tests.push((q, q.inputs.iter().map(|k| offsets[k]).collect::<Vec<_>>()));
        }
        if work.iter().any(|v| v.blocked) {
            for v in &mut work {
                if !v.blocked && v.choices.iter().any(|a| a.local != Rejected) {
                    v.row.reasons.insert(("missing-assignment", None));
                    v.blocked = true;
                }
            }
        } else {
            search(&mut work, &tests, site, &mut witness, &mut charged)?;
        }
        let bytes = witness
            .facts
            .iter()
            .chain(&witness.sources)
            .map(|x| x.len() + 3)
            .sum::<usize>();
        let Some(remaining) = budget.checked_sub(bytes.saturating_mul(work.len())) else {
            // Already charged by search: resume at the *next* component.
            overflow = true;
            rows.clear();
            continue;
        };
        budget = remaining;
        let facts = Arc::new(witness.facts);
        let sources = Arc::new(witness.sources);
        for mut v in work {
            finish(&mut v);
            v.row.facts = facts.clone();
            v.row.sources = sources.clone();
            rows.push(v.row);
        }
    }
    if overflow { Err(LARGE) } else { Ok(rows) }
}

fn charge(charged: &mut usize, prefixes: usize, choices: usize) -> Result<()> {
    let attempts = prefixes.saturating_mul(choices);
    if attempts > 1048576 - *charged {
        return Err(limit("assignments"));
    }
    *charged += attempts;
    Ok(())
}

// A report refusal is lower priority than the extension limit. Check the
// entire component for blockers before charging anything, then only assess
// choices that can affect a later prefix. No joint results are retained.
// The pinned 442-edge index cannot exhaust traversal: even walking every
// distinct child once examines at most 442² edges, below 262,144.
fn account(
    site: &mut Site,
    members: &Map<S, &Use>,
    defs: &Map<&str, Native>,
    charged: &mut usize,
) -> Result<()> {
    let mut inputs = Vec::with_capacity(members.len());
    for (k, &u) in members {
        let n = defs.get(&**k).ok_or(invalid("dangling"))?;
        if local::blocked(site, u, n) {
            return Ok(());
        }
        inputs.push((u, n));
    }
    let mut prefixes = 1;
    for (i, (u, n)) in inputs.into_iter().enumerate() {
        charge(charged, prefixes, local::count(site, u, n))?;
        if i + 1 < members.len() {
            prefixes *= local::survivors(site, u, n)?;
            if prefixes == 0 {
                break;
            }
        }
    }
    Ok(())
}
fn finish(v: &mut Work) {
    if v.blocked {
        return;
    }
    let mut winners = vec![];
    let mut unknown = false;
    for a in &v.choices {
        match a.joint {
            Proven => winners.push(a),
            Unknown => unknown = true,
            Rejected if a.local != Rejected => {
                v.row
                    .reasons
                    .insert(("no-assignment", Some(a.point.clone())));
            }
            _ => (),
        }
    }
    let row = &mut v.row;
    row.decision = match winners.as_slice() {
        [_, _, ..] => {
            row.reasons.insert(("multiple", None));
            "ambiguous"
        }
        _ if unknown => "insufficient",
        [a] => {
            row.reasons.insert(("unique", Some(a.point.clone())));
            row.selected = Some(match &a.recipe {
                Some(d) => json!({"derivation":d}),
                None => json!({"point":a.point}),
            });
            "determinate"
        }
        _ => "incompatible",
    };
}
mod joint;
type Test<'a> = (&'a Constraint, Vec<usize>);
fn search(
    work: &mut [Work],
    rules: &[Test],
    site: &Site,
    w: &mut Witness,
    charged: &mut usize,
) -> Result<()> {
    // At depth d DFS attempts every local choice once for each surviving
    // prefix. No joint predicate prunes prefixes. Charge exactly that count
    // before projecting the full leaves, even when the last axis is empty.
    let mut leaves = 1;
    let mut axes = Vec::new();
    for v in work.iter() {
        charge(charged, leaves, v.choices.len())?;
        let axis: Vec<_> = v
            .choices
            .iter()
            .enumerate()
            .filter_map(|(i, a)| (a.local != Rejected).then_some(i))
            .collect();
        if axis.is_empty() {
            return Ok(());
        }
        leaves *= axis.len();
        axes.push(axis);
    }
    joint::project(work, &axes, leaves, rules, site, w);
    Ok(())
}

#[cfg(test)]
mod controls;
