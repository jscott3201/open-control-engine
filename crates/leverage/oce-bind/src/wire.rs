//! Closed wire shapes, global identity and reference checks before matching.
use super::*;
use serde::Deserialize;
pub const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
pub const POINT: &str = "https://brickschema.org/schema/Brick#hasPoint";
pub const PART: &str = "https://brickschema.org/schema/Brick#hasPart";
pub const FEEDS: &str = "https://brickschema.org/schema/Brick#feeds";
pub const FIELDS: [&str; 6] = [
    "class",
    "equipment",
    "selector",
    "sourceUnit",
    "unit",
    "derivation",
];
type List = Vec<S>;
type Opt = Option<S>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: S,
    pub scenario: S,
    pub bundle: S,
    pub root: S,
    cxf_sha256: S,
    index_sha256: S,
    sources: Vec<(S, S, S, S)>,
    pub triples: Vec<(S, S, S, S)>,
    pub host: Host,
    pub proposals: Vec<(S, List)>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    schema: S,
    brick_sha256: S,
    oco_sha256: S,
    pub edges: Vec<(S, S)>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub scope: Vec<(S, S, S)>,
    pub uses: Vec<Use>,
    pub domains: Vec<(S, S, Domain, Engineering)>,
    pub constraints: Vec<Constraint>,
    pub pairings: Vec<(S, S, List, bool)>,
    pub service: Vec<(S, S, S, bool)>,
    pub populations: Vec<(S, S, List)>,
    pub feedback: Vec<(S, S, S, bool)>,
    pub methods: Vec<Method>,
    pub derivations: Vec<Recipe>,
}
// The wire reader checks for arrays before decoding these fixed-position rows.
#[derive(Deserialize)]
pub struct Use {
    pub id: S,
    pub input: S,
    pub context: Opt,
    pub anchor: Opt,
    pub served: Opt,
    pub fields: List,
    pub engineering: Engineering,
    pub sources: List,
    pub quantity_refs: List,
    pub scale_refs: List,
}
#[derive(Deserialize)]
pub struct Constraint {
    pub id: S,
    pub relation: S,
    pub scope: S,
    pub inputs: List,
    pub sources: List,
}
#[derive(Deserialize)]
pub struct Method {
    pub id: S,
    pub input: S,
    pub operation: (S, S),
    pub aggregate: bool,
    pub alternatives: Vec<(S, S, List)>,
    pub sources: List,
}
#[derive(Deserialize)]
pub struct Recipe {
    pub id: S,
    pub output: S,
    pub scope: S,
    pub method: S,
    pub population: Opt,
    pub groups: Vec<(Opt, S, S, List)>,
    pub sources: List,
}
pub type Engineering = (Opt, Opt, Opt, Option<(S, Vec<(i64, S, S)>)>);
#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Real {
    pub value: f64,
    pub bits: S,
}
#[derive(Deserialize, PartialEq)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Domain {
    Boolean {},
    Integer {
        min: S,
        max: S,
    },
    Enum {
        class: S,
        min: i64,
        max: i64,
    },
    Real {
        #[serde(deserialize_with = "endpoint")]
        min: Option<Real>,
        #[serde(deserialize_with = "endpoint")]
        max: Option<Real>,
    },
}
fn endpoint<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Real>, D::Error> {
    Option::deserialize(d)
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn unique<T: Ord>(items: impl IntoIterator<Item = T>) -> bool {
    let mut seen = Set::new();
    items.into_iter().all(|x| seen.insert(x))
}
mod iri;
mod json;
#[derive(Default)]
struct Checks<'a> {
    terms: Set<&'a str>,
    ids: Set<&'a str>,
    malformed: bool,
    dup: bool,
    unknown: bool,
    dangling: bool,
    long: bool,
}
impl<'a> Checks<'a> {
    fn id(&mut self, x: &'a S) {
        self.malformed |= x.is_empty();
        self.unknown |= x.starts_with("index:");
        self.dup |= !self.ids.insert(x);
    }
    fn iri(&mut self, x: &'a S) {
        self.long |= x.len() > 1024;
        self.terms.insert(x);
        self.malformed |= !iri::absolute(x);
    }
    fn citations(&mut self, xs: &'a List, sources: &Set<&S>) {
        self.malformed |= xs.is_empty();
        self.refs(xs, sources, false);
    }
    fn refs(&mut self, xs: &'a List, allowed: &Set<&S>, iri: bool) {
        self.dup |= !unique(xs);
        for x in xs {
            if iri {
                self.iri(x)
            }
            self.dangling |= !allowed.contains(x);
        }
    }
    fn eng(&mut self, e: &'a Engineering) {
        if let Some(q) = &e.2 {
            self.iri(q)
        }
        self.malformed |= [&e.0, &e.1].into_iter().flatten().any(|x| x.is_empty());
        if let Some((name, items)) = &e.3 {
            self.malformed |= name.is_empty()
                || items.is_empty()
                || items.iter().any(|(_, id, s)| id.is_empty() || s.is_empty());
            self.dup |= !unique(items.iter().map(|x| x.0))
                || !unique(items.iter().map(|x| &x.1))
                || !unique(items.iter().map(|x| &x.2));
        }
    }
    fn fallback(&mut self, b: &S, f: &S) {
        self.malformed |= b.is_empty();
        self.unknown |= !matches!(&**f, "none" | "feedback-absent");
    }
}
impl Domain {
    fn valid(&self) -> bool {
        match self {
            Self::Boolean {} => true,
            Self::Integer { min, max } => {
                matches!((min.parse::<i64>(),max.parse::<i64>()),(Ok(a),Ok(b)) if a<=b&&a.to_string()==**min&&b.to_string()==**max)
            }
            Self::Enum { class, min, max } => !class.is_empty() && min <= max,
            Self::Real { min, max } => {
                [min, max].into_iter().flatten().all(|v| {
                    v.value.is_finite() && format!("{:016x}", v.value.to_bits()) == *v.bits
                }) && !matches!((min,max),(Some(a),Some(b)) if a.value>b.value)
            }
        }
    }
}
pub fn read(bytes: &[u8], subject: &[u8], index: &[u8]) -> Result<(Request, Index, Engine)> {
    for (n, max, k) in [
        (bytes.len(), MAX_BYTES, "request-bytes"),
        (subject.len(), oce_api::MAX_CXF_BYTES, "subject-bytes"),
        (index.len(), MAX_BYTES, "index-bytes"),
    ] {
        if n > max {
            return Err(limit(k));
        }
    }
    let mut c = Checks::default();
    let (r, idx) = json::read(bytes, index, &mut c)?;
    let h = &r.host;
    c.unknown |= &*r.schema != "oce/bind/v1" || &*idx.schema != "oce/equipment/v1";
    c.malformed = r.scenario.is_empty()
        || r.bundle.is_empty()
        || [
            &r.cxf_sha256,
            &r.index_sha256,
            &idx.brick_sha256,
            &idx.oco_sha256,
        ]
        .iter()
        .any(|s| !hex(s, 64));
    c.iri(&r.root);
    for (a, b) in &idx.edges {
        c.iri(a);
        c.iri(b)
    }
    c.dup |= !unique(&idx.edges);
    let mut nodes = Set::new();
    let mut spo = Set::new();
    let mut sources = Set::new();
    let mut subjects = Set::new();
    let mut uncited_subject = false;
    for (id, commit, path, digest) in &r.sources {
        c.id(id);
        sources.insert(id);
        if digest == &r.cxf_sha256 {
            subjects.insert(id);
        }
        c.malformed |= !hex(commit, 40) || path.is_empty() || !hex(digest, 64);
    }
    for (id, a, p, b) in &r.triples {
        c.id(id);
        c.iri(a);
        c.iri(p);
        c.iri(b);
        nodes.insert(a);
        if &**p != TYPE {
            nodes.insert(b);
        }
        c.unknown |= !matches!(&**p, TYPE | POINT | PART | FEEDS);
        c.dup |= !spo.insert((a, p, b));
    }
    let mut scopes = Set::new();
    for (id, k, n) in &h.scope {
        c.id(id);
        c.iri(n);
        nodes.insert(n);
        scopes.insert(id);
        c.unknown |= !matches!(&**k, "unit" | "site" | "space" | "device" | "loop");
    }
    let mut outputs = Set::new();
    for d in &h.derivations {
        nodes.insert(&d.output);
        c.dup |= !outputs.insert(&d.output);
    }
    let mut inputs = Set::new();
    for u in &h.uses {
        c.id(&u.id);
        c.iri(&u.input);
        c.dup |= !inputs.insert(&u.input) || !unique(&u.fields);
        c.unknown |= u.fields.iter().any(|f| !FIELDS.contains(&&**f));
        c.malformed |= !u.fields.iter().any(|x| &**x == "class");
        for s in [&u.context, &u.anchor, &u.served].into_iter().flatten() {
            c.dangling |= !scopes.contains(s)
        }
        c.eng(&u.engineering);
        c.citations(&u.sources, &sources);
        uncited_subject |= !u.sources.iter().any(|id| subjects.contains(id));
        let refs = u.sources.iter().collect();
        c.refs(&u.quantity_refs, &refs, false);
        c.refs(&u.scale_refs, &refs, false);
    }
    let mut proposals = Set::new();
    for (i, ps) in &r.proposals {
        c.iri(i);
        c.dup |= !proposals.insert(i);
        c.dangling |= !inputs.contains(i);
        c.refs(ps, &nodes, true);
    }
    for (id, p, d, e) in &h.domains {
        c.id(id);
        c.iri(p);
        c.dangling |= !nodes.contains(p);
        c.malformed |= !d.valid();
        c.eng(e);
    }
    let mut rules = Map::new();
    for q in &h.constraints {
        c.id(&q.id);
        // A pairing must fit every declaration of its ID, even when a
        // duplicate would otherwise mask a higher-priority shape error.
        let arity = rules.entry(&q.id).or_insert(Some(q.inputs.len()));
        if *arity != Some(q.inputs.len()) || &*q.relation == "distinct" {
            *arity = None;
        }
        c.unknown |= !matches!(&*q.relation, "pair" | "role" | "distinct");
        c.dangling |= !scopes.contains(&q.scope);
        c.malformed |= q.inputs.is_empty();
        c.refs(&q.inputs, &inputs, true);
        c.citations(&q.sources, &sources);
    }
    for (id, k, ps, _) in &h.pairings {
        c.id(id);
        if let Some(arity) = rules.get(k) {
            c.malformed |= *arity != Some(ps.len())
        } else {
            c.dangling = true
        }
        for p in ps {
            c.iri(p);
            c.dangling |= !nodes.contains(p)
        }
    }
    for (id, n, s, _) in &h.service {
        c.id(id);
        c.iri(n);
        c.dangling |= !nodes.contains(n) || !scopes.contains(s)
    }
    let mut pops = Map::new();
    for (id, s, ms) in &h.populations {
        c.id(id);
        pops.insert(id, ms.iter().collect::<Set<_>>());
        c.dangling |= !scopes.contains(s);
        c.refs(ms, &nodes, true);
    }
    for (id, p, m, _) in &h.feedback {
        c.id(id);
        c.iri(m);
        c.dangling |= !pops.get(p).is_some_and(|ms| ms.contains(m));
    }
    let mut methods = Set::new();
    let mut keyed = Set::new();
    for m in &h.methods {
        c.id(&m.id);
        methods.insert(&m.id);
        c.iri(&m.input);
        c.dup |= !keyed.insert(&m.input) || !unique(m.alternatives.iter().map(|a| &a.0));
        c.dangling |= !inputs.contains(&m.input);
        match &*m.operation.0 {
            "function" => c.iri(&m.operation.1),
            "computation" => c.malformed |= m.operation.1.is_empty(),
            _ => c.unknown = true,
        }
        for (b, f, cs) in &m.alternatives {
            c.fallback(b, f);
            for t in cs {
                c.iri(t)
            }
        }
        c.citations(&m.sources, &sources);
    }
    for d in &h.derivations {
        c.id(&d.id);
        c.iri(&d.output);
        c.dangling |= !scopes.contains(&d.scope)
            || !methods.contains(&d.method)
            || d.population.as_ref().is_some_and(|p| !pops.contains_key(p));
        for (m, b, f, ps) in &d.groups {
            c.fallback(b, f);
            for n in m.iter().chain(ps) {
                c.iri(n);
                c.dangling |= !nodes.contains(n)
            }
        }
        c.citations(&d.sources, &sources);
    }
    for (bad, key) in [
        (c.long, "term-bytes"),
        (c.terms.len() > 65536, "terms"),
        (r.triples.len() > 16384, "triples"),
        (idx.edges.len() > 32768, "edges"),
    ] {
        if bad {
            return Err(limit(key));
        }
    }
    let mut engine = Engine::new();
    if c.malformed || engine.load_cxf(subject).is_err() {
        return Err(invalid("malformed"));
    }
    for (bad, key) in [
        (c.dup, "duplicate"),
        (c.unknown, "unknown"),
        (c.dangling, "dangling"),
    ] {
        if bad {
            return Err(invalid(key));
        }
    }
    let inputs: Set<&str> = inputs.into_iter().map(|x| x.as_ref()).collect();
    let defs = engine.io().required_inputs();
    if defs.len() != inputs.len() || defs.iter().any(|d| !inputs.contains(d.path.as_str())) {
        return Err(invalid("dangling"));
    }
    if uncited_subject
        || hash(index) != INDEX_SHA256
        || &*r.index_sha256 != INDEX_SHA256
        || &*idx.brick_sha256 != "f665c93e5426a66257a8f34173ceb87a4674b9b15286e0390a5a61cfb905f8a9"
        || &*idx.oco_sha256 != "7a210a0df063cc3592bd677dbee8e8ba16a061a5fd23c2e2b182d798b8933ee7"
        || hash(subject) != *r.cxf_sha256
        || engine.semantic_interface().is_none_or(|x| x.root != r.root)
    {
        return Err(invalid("mismatch"));
    }
    Ok((r, idx, engine))
}
