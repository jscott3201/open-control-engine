//! Commissioning evidence only. Check every member at a stage before advancing.
use super::{local::Codes, site::*, wire::Use, *};
use oce_api::semantic::Claim;
const MAX: &str = "https://w3id.org/open-control/brick#MaximumValue";
const SENSOR: &str = "https://brickschema.org/schema/Brick#Valve_Position_Sensor";
const COMMAND: &str = "https://brickschema.org/schema/Brick#Valve_Position_Command";
pub fn check(site: &Site, u: &Use, x: &S, claim: &Claim, codes: &mut Codes) -> Option<S> {
    let fail = |codes: &mut Codes, k| {
        codes.insert(k);
        None
    };
    let Some(d) = site.recipes.get(x) else {
        return fail(codes, "missing-derivation");
    };
    let m = site.methods[&d.method];
    let (tag, name, classes) = match claim {
        Claim::Function(n, cs) => ("function", n, cs),
        Claim::Computation(n, cs) => ("computation", n, cs),
        _ => return fail(codes, "wrong-derivation"),
    };
    let maximum = tag == "function" && name == MAX;
    if m.input != u.input
        || &*m.operation.0 != tag
        || &*m.operation.1 != name
        || maximum && !m.aggregate
        || !m.aggregate
            && (d.population.is_some() || d.groups.len() != 1 || d.groups[0].0.is_some())
    {
        return fail(codes, "wrong-derivation");
    }
    if m.aggregate {
        let Some(id) = &d.population else {
            return fail(codes, "missing-population");
        };
        let (_, scope, members) = site.populations[id];
        let groups: Set<_> = d.groups.iter().filter_map(|g| g.0.as_ref()).collect();
        if scope != &d.scope
            || members.is_empty()
            || groups.len() != d.groups.len()
            || groups.len() != members.len()
            || !members.iter().all(|n| groups.contains(n))
        {
            return fail(codes, "wrong-population");
        }
    }
    let mixed =
        maximum && classes.iter().any(|c| c == SENSOR) && classes.iter().any(|c| c == COMMAND);
    let alternatives: Map<_, _> = m.alternatives.iter().map(|a| (&a.0, a)).collect();
    for (_, branch, f, ps) in &d.groups {
        let Some((_, policy, cs)) = alternatives.get(branch) else {
            return fail(codes, "wrong-derivation");
        };
        let fallback = if mixed && cs.iter().any(|t| &**t == COMMAND) {
            "feedback-absent"
        } else {
            "none"
        };
        let mut remaining = classes.iter();
        if f != policy
            || &**f != fallback
            || ps.len() != cs.len()
            || m.aggregate && ps.is_empty()
            || maximum && ps.len() != 1
            || ps.is_empty() != classes.is_empty()
            || cs.iter().any(|class| !remaining.any(|v| v == &**class))
        {
            return fail(codes, "wrong-derivation");
        }
    }
    let mut failed = false;
    for (_, b, _, ps) in &d.groups {
        for (p, t) in ps.iter().zip(&alternatives[b].2) {
            let ts = links(&site.types, p);
            if !ts.iter().any(|a| &a.0 == t) {
                failed = true;
                codes.insert(if ts.is_empty() {
                    "missing-class"
                } else {
                    "wrong-class"
                });
            }
        }
    }
    if failed {
        return None;
    }
    // Only after all source classes pass can source ownership be tested.
    // A serving selector locates the output but cannot supply this anchor.
    let missing_anchor = !m.aggregate && !d.groups[0].3.is_empty() && u.anchor.is_none();
    if missing_anchor {
        codes.insert("missing-scope");
    }
    for (member, _, _, ps) in &d.groups {
        for p in ps {
            let os = links(&site.owners, p);
            // An asserted owner cannot be outside an unknown scalar scope.
            // Absence of any owner is still independently observable.
            if missing_anchor && !os.is_empty() {
                continue;
            }
            let valid = os.iter().any(|(owner, _)| match member {
                Some(n) => n == owner,
                None => u.anchor.as_ref().is_some_and(|k| {
                    let a = &site.scopes[k].1;
                    owner == a || links(&site.parents, owner).iter().any(|v| &v.0 == a)
                }),
            });
            if !valid {
                failed = true;
                codes.insert(if os.is_empty() {
                    "missing-ownership"
                } else {
                    "wrong-ownership"
                });
            }
        }
    }
    if failed {
        return None;
    }
    if let Some(pop) = &d.population {
        for (member, _, f, _) in &d.groups {
            if &**f == "feedback-absent"
                && let Some(n) = member
            {
                let v = site.feedback.get(&(pop.clone(), n.clone()));
                match v.map(|v| (v.yes, v.no)) {
                    Some((false, true)) => continue,
                    Some((true, true)) => codes.insert("fact-conflict"),
                    Some((true, false)) => codes.insert("wrong-feedback"),
                    _ => codes.insert("missing-feedback"),
                };
                failed = true;
            }
        }
    }
    (!failed && !missing_anchor).then(|| d.id.clone())
}
