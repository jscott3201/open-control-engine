//! Indexed site facts and component-local witness collection.
use super::{wire::*, *};
#[derive(Default)]
pub struct Witness {
    pub facts: Set<S>,
    pub sources: Set<S>,
    // Only the ID union is emitted. Avoid walking a shared owner or a large
    // corroborating vote list again for every candidate and every full tuple.
    owners: Set<S>,
    parts: Set<S>,
    pub rows: usize,
    pub equipment: Map<S, Map<S, Option<bool>>>,
}
impl Witness {
    pub fn votes(&mut self, v: &Votes) {
        if v.ids.first().is_some_and(|id| !self.facts.contains(id)) {
            self.facts.extend(v.ids.iter().cloned())
        }
    }
    pub fn cite(&mut self, id: &S, refs: &[S]) {
        self.facts.insert(id.clone());
        self.sources.extend(refs.iter().cloned())
    }
}
#[derive(Default)]
pub struct Votes {
    pub yes: bool,
    pub no: bool,
    pub ids: Vec<S>,
}
impl Votes {
    pub fn add(&mut self, id: &S, v: bool) {
        self.yes |= v;
        self.no |= !v;
        self.ids.push(id.clone())
    }
    pub fn reason(&self, missing: &'static str, wrong: &'static str) -> Option<&'static str> {
        match (self.yes, self.no) {
            (true, false) => None,
            (false, true) => Some(wrong),
            (false, false) => Some(missing),
            _ => Some("fact-conflict"),
        }
    }
}
type Links = Map<S, Vec<(S, S)>>;
#[derive(Default)]
pub struct Site<'a> {
    pub types: Links,
    pub instances: Links,
    pub owners: Links,
    pub parents: Links,
    pub scopes: Map<S, (S, S)>,
    pub domains: Map<S, Vec<&'a (S, S, Domain, Engineering)>>,
    pub methods: Map<S, &'a Method>,
    pub by_input: Map<S, &'a Method>,
    pub recipes: Map<S, &'a Recipe>,
    pub populations: Map<S, &'a (S, S, Vec<S>)>,
    pub feedback: Map<(S, S), Votes>,
    pub pairings: Map<S, Map<Vec<S>, Votes>>,
    pub roles: Set<S>,
    pub proposals: Map<S, Vec<S>>,
    pub provided: Map<S, &'a Provided>,
    pub equipment: equipment::Equipment,
    service: Map<(S, S), Votes>,
    feeds: Map<(S, S), S>,
}
impl<'a> Site<'a> {
    pub fn new(r: &'a Request, idx: &Index) -> Self {
        let mut s = Self {
            equipment: equipment::Equipment::new(&idx.edges),
            ..Self::default()
        };
        let h = &r.host;
        for (id, a, p, b) in &r.triples {
            let link = |map: &mut Links, x: &S, y: &S| {
                map.entry(x.clone())
                    .or_default()
                    .push((y.clone(), id.clone()))
            };
            match &**p {
                TYPE => {
                    link(&mut s.types, a, b);
                    link(&mut s.instances, b, a)
                }
                POINT => link(&mut s.owners, b, a),
                PART => link(&mut s.parents, b, a),
                _ => {
                    s.feeds.insert((a.clone(), b.clone()), id.clone());
                }
            }
        }
        for l in [&mut s.types, &mut s.owners, &mut s.parents] {
            for v in l.values_mut() {
                v.sort()
            }
        }
        for (id, k, n) in &h.scope {
            s.scopes.insert(id.clone(), (k.clone(), n.clone()));
        }
        for d in &h.domains {
            s.domains.entry(d.1.clone()).or_default().push(d);
        }
        for m in &h.methods {
            s.methods.insert(m.id.clone(), m);
            s.by_input.insert(m.input.clone(), m);
        }
        for d in &h.derivations {
            s.recipes.insert(d.output.clone(), d);
        }
        for p in &h.provided {
            s.provided.insert(p.input.clone(), p);
        }
        for p in &h.populations {
            s.populations.insert(p.0.clone(), p);
        }
        for (id, a, b, v) in &h.feedback {
            s.feedback
                .entry((a.clone(), b.clone()))
                .or_default()
                .add(id, *v)
        }
        for (id, a, b, v) in &h.service {
            s.service
                .entry((a.clone(), b.clone()))
                .or_default()
                .add(id, *v)
        }
        for (id, a, ps, v) in &h.pairings {
            s.pairings
                .entry(a.clone())
                .or_default()
                .entry(ps.clone())
                .or_default()
                .add(id, *v)
        }
        for q in &h.constraints {
            if &*q.relation == "role" {
                s.roles.extend(q.inputs.iter().cloned())
            }
        }
        s.proposals.extend(r.proposals.iter().cloned());
        s
    }
    pub fn service(&self, n: &S, k: &S, w: &mut Witness) -> Option<&'static str> {
        let mut votes = Votes::default();
        if let Some(id) = self.feeds.get(&(n.clone(), self.scopes[k].1.clone())) {
            votes.yes = true;
            w.facts.insert(id.clone());
        }
        if let Some(v) = self.service.get(&(n.clone(), k.clone())) {
            votes.yes |= v.yes;
            votes.no = v.no;
            w.votes(v)
        }
        votes.reason("missing-service", "wrong-service")
    }
    pub fn witness(&self, u: &Use, x: &S, part: bool, w: &mut Witness) {
        let f = &mut w.facts;
        f.extend(
            self.domains
                .get(x)
                .into_iter()
                .flatten()
                .map(|d| d.0.clone()),
        );
        let d = self.recipes.get(x);
        let scope = d.map(|d| &self.scopes[&d.scope].1);
        let owners = links(&self.owners, x);
        ids(f, links(&self.types, x));
        ids(f, owners);
        for n in owners.iter().map(|a| &a.0).chain(scope) {
            if w.owners.insert(n.clone()) {
                ids(&mut w.facts, links(&self.types, n));
            }
            if part {
                if w.parts.insert(n.clone()) {
                    ids(&mut w.facts, links(&self.parents, n));
                }
            } else if let Some(k) = &u.served {
                self.service(n, k, w);
            }
        }
        if part && let (Some(k), Some(a)) = (&u.served, &u.anchor) {
            self.service(&self.scopes[a].1, k, w);
        }
        if let Some(d) = d {
            w.cite(&d.id, &d.sources);
            let m = self.methods[&d.method];
            w.cite(&m.id, &m.sources);
            if let Some(p) = &d.population {
                w.facts.insert(p.clone());
                for n in &self.populations[p].2 {
                    if let Some(v) = self.feedback.get(&(p.clone(), n.clone())) {
                        w.votes(v);
                    }
                }
            }
            for (_, _, _, ps) in &d.groups {
                for p in ps {
                    ids(&mut w.facts, links(&self.types, p));
                    let os = links(&self.owners, p);
                    ids(&mut w.facts, os);
                    if !m.aggregate
                        && let Some(a) = &u.anchor
                    {
                        for (o, _) in os {
                            for (parent, id) in links(&self.parents, o) {
                                if parent == &self.scopes[a].1 {
                                    w.facts.insert(id.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
pub fn links<'a>(map: &'a Links, key: &S) -> &'a [(S, S)] {
    map.get(key).map_or(&[], Vec::as_slice)
}
pub fn ids(set: &mut Set<S>, rows: &[(S, S)]) {
    set.extend(rows.iter().map(|a| a.1.clone()))
}
