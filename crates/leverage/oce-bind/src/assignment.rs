//! Connected components and iterative depth-first extension. Never materialize a product.
use super::{
    local::{
        self, Native,
        Score::{self, *},
        Work,
    },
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
fn components(r: &Request, site: &mut Site, mut defs: Map<&str, Native>) -> Result<Vec<Row>> {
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
        if witness.rows.saturating_mul(witness.rows).saturating_mul(10) > budget {
            return Err(LARGE);
        }
        let mut work = vec![];
        let mut offsets = Map::new();
        for (k, u) in members {
            offsets.insert(k.clone(), work.len());
            let n = defs.remove(&*k).ok_or(invalid("dangling"))?;
            work.push(local::evaluate(site, u, n, &mut witness, &mut budget)?);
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
        budget = budget
            .checked_sub(bytes.saturating_mul(work.len()))
            .ok_or(LARGE)?;
        let facts = Arc::new(witness.facts);
        let sources = Arc::new(witness.sources);
        for mut v in work {
            finish(&mut v);
            v.row.facts = facts.clone();
            v.row.sources = sources.clone();
            rows.push(v.row);
        }
    }
    Ok(rows)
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
type Test<'a> = (&'a Constraint, Vec<usize>);
fn search(
    work: &mut [Work],
    rules: &[Test],
    site: &Site,
    w: &mut Witness,
    charged: &mut usize,
) -> Result<()> {
    let mut pos = vec![0; work.len()];
    let mut depth = 0;
    loop {
        if pos[depth] == work[depth].choices.len() {
            pos[depth] = 0;
            if depth == 0 {
                break;
            }
            depth -= 1;
            pos[depth] += 1;
            continue;
        }
        if *charged == 1048576 {
            return Err(limit("assignments"));
        }
        *charged += 1;
        if work[depth].choices[pos[depth]].local != Rejected {
            if depth + 1 < work.len() {
                depth += 1;
                continue;
            }
            tuple(work, &pos, rules, site, w);
        }
        pos[depth] += 1;
    }
    Ok(())
}
fn tuple(work: &mut [Work], pos: &[usize], rules: &[Test], site: &Site, w: &mut Witness) {
    let mut rank = Proven;
    for (v, &i) in work.iter().zip(pos) {
        rank = rank.min(v.choices[i].local)
    }
    for (q, indices) in rules {
        let points: Vec<_> = indices
            .iter()
            .map(|&i| work[i].choices[pos[i]].point.clone())
            .collect();
        let reason = if &*q.relation == "distinct" {
            (points.iter().collect::<Set<_>>().len() != points.len()).then_some("wrong-distinct")
        } else {
            let (missing, wrong) = if &*q.relation == "pair" {
                ("missing-pair", "wrong-pair")
            } else {
                ("missing-role", "wrong-role")
            };
            if let Some(v) = site.pairings.get(&(q.id.clone(), points)) {
                w.votes(v);
                v.reason(missing, wrong)
            } else {
                Some(missing)
            }
        };
        if let Some(k) = reason {
            rank = Score::min(rank, local::score(k));
            for &i in indices {
                let v = &mut work[i];
                v.row
                    .reasons
                    .insert((k, Some(v.choices[pos[i]].point.clone())));
            }
        }
    }
    for (v, &i) in work.iter_mut().zip(pos) {
        let a = &mut v.choices[i];
        a.joint = a.joint.max(rank)
    }
}

#[cfg(test)]
mod controls;
