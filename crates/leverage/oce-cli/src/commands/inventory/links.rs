//! Exact pre-elision endpoint identities, pass-through peers and configured port names.
use super::{Failure, Result, View, Writer};
use oce_api::{
    ClassPorts, ClassPortsBudget, ClassPortsError, Topology, TopologyBlock, Value,
    resolved_model::InventoryDto,
    semantic::{Declaration, Dir, Endpoint, Interface},
};
use oce_vocab::{ClassVocab, PortElement, Side, TextOrigin};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt::Write,
    rc::Rc,
    sync::Arc,
};

#[cfg(test)]
mod cost;
#[cfg(test)]
mod tests;

#[derive(Ord, PartialOrd, Eq, PartialEq)]
enum Native {
    Real(u64),
    Integer(i64),
    Boolean(bool),
    String(Arc<str>),
    Enum(u32, u32),
}

impl From<&Value> for Native {
    fn from(v: &Value) -> Self {
        match v {
            Value::Real(x) => Self::Real(x.to_bits()),
            Value::Integer(x) => Self::Integer(*x),
            Value::Boolean(x) => Self::Boolean(*x),
            Value::String(x) => Self::String(x.clone()),
            Value::Enum { class, ordinal } => Self::Enum(class.0, *ordinal),
        }
    }
}

type Signature = (Arc<str>, Vec<(Arc<str>, Native)>);
#[derive(Default)]
struct Cache {
    signatures: BTreeMap<Signature, Rc<ClassPorts>>,
}
impl Cache {
    fn resolve(
        &mut self,
        class: &Arc<str>,
        params: &[(Arc<str>, Value)],
        probe: impl FnOnce(&str, &[(&str, Value)]) -> std::result::Result<ClassPorts, ClassPortsError>,
    ) -> Result<Rc<ClassPorts>> {
        let mut sorted: Vec<_> = params.iter().collect();
        sorted.sort_unstable_by_key(|(name, _)| name);
        if sorted.windows(2).any(|p| p[0].0 == p[1].0) {
            return Err(Failure::Inconsistent);
        }
        let key = (
            class.clone(),
            sorted
                .iter()
                .map(|(n, v)| (n.clone(), Native::from(v)))
                .collect(),
        );
        if let Some(ports) = self.signatures.get(&key) {
            return Ok(ports.clone());
        }
        let pairs: Vec<_> = sorted
            .into_iter()
            .map(|(n, v)| (n.as_ref(), v.clone()))
            .collect();
        let ports = Rc::new(probe(class, &pairs).map_err(refusal)?);
        self.signatures.insert(key, ports.clone());
        Ok(ports)
    }
}

fn refusal(error: ClassPortsError) -> Failure {
    use ClassPortsError::*;
    let (cause, detail) = match error {
        ConstructedWordsExceeded {
            attempted, limit, ..
        } => (
            "constructed-words-exceeded",
            format!("constructed words: attempted {attempted}, limit {limit}"),
        ),
        ScalarPortsExceeded {
            attempted, limit, ..
        } => (
            "scalar-ports-exceeded",
            format!("resolved scalar ports: attempted {attempted}, limit {limit}"),
        ),
        UnknownClass { .. } => ("unknown-class", "unknown class".into()),
        InvalidParameters { .. } => ("invalid-parameters", "invalid parameters".into()),
        NameCollision { .. } => ("name-collision", "port name collision".into()),
        Unresolvable { .. } => ("unresolvable", "unresolvable port".into()),
        // `tests/public_errors_and_reports.rs` holds that every refusal is named above.
        _ => return Failure::Inconsistent,
    };
    Failure::Ports(
        cause,
        format!("{detail}; inspect with oce points --all <file>"),
    )
}

/// Address and length only memoize a lookup. All slices live through the join;
/// equal text in separate allocations still resolves to the same exact key.
#[derive(Default)]
struct Names<'a> {
    allocations: HashMap<(*const u8, usize), usize>,
    text: HashMap<&'a str, usize>,
    #[cfg(test)]
    scanned: usize,
}

impl<'a> Names<'a> {
    fn key(&mut self, s: &'a str) -> usize {
        *self
            .allocations
            .entry((s.as_ptr(), s.len()))
            .or_insert_with(|| {
                #[cfg(test)]
                {
                    self.scanned += s.len();
                }
                let next = self.text.len();
                *self.text.entry(s).or_insert(next)
            })
    }
}

pub(super) struct Links<'a> {
    blocks: Vec<TopologyBlock>,
    ports: BTreeMap<usize, Rc<ClassPorts>>,
    vocabulary: BTreeMap<Arc<str>, Option<ClassVocab<'static>>>,
    rows: BTreeMap<&'a str, Vec<Link<'a>>>,
    #[cfg(test)]
    scanned: usize,
}
#[derive(Clone, Copy)]
enum Link<'a> {
    Child(&'a Endpoint, usize),
    Wire(&'a str),
}
impl<'a> Link<'a> {
    fn key(self) -> (&'a str, bool, &'a str, bool, usize) {
        match self {
            Self::Child(e, _) => (&e.iri, false, &e.owner, e.direction == Dir::Out, e.port),
            Self::Wire(peer) => (peer, true, "", false, 0),
        }
    }
}
impl<'a> Links<'a> {
    pub fn new(
        topology: Topology,
        interface: &'a Interface,
        durable: &InventoryDto,
        view: View,
    ) -> Result<Self> {
        let mut budget = ClassPortsBudget::default();
        Self::with_probe(topology, interface, durable, view, |c, p| {
            budget.resolve(c, p)
        })
    }

    fn with_probe(
        mut topology: Topology,
        interface: &'a Interface,
        durable: &InventoryDto,
        view: View,
        mut probe: impl FnMut(
            &str,
            &[(&str, Value)],
        ) -> std::result::Result<ClassPorts, ClassPortsError>,
    ) -> Result<Self> {
        // Reserve for every distinct identity of a consistent join so growing
        // the text table cannot rehash a long shared key as more targets arrive.
        let mut names = Names {
            text: HashMap::with_capacity(
                topology.blocks.len()
                    + interface.declarations.len()
                    + durable
                        .declarations
                        .iter()
                        .map(|d| d.links.len())
                        .sum::<usize>(),
            ),
            ..Names::default()
        };
        topology
            .blocks
            .sort_unstable_by(|a, b| a.instance_path.cmp(&b.instance_path));
        let mut blocks = HashMap::new();
        for (i, block) in topology.blocks.iter().enumerate() {
            if blocks.insert(names.key(&block.instance_path), i).is_some() {
                return Err(Failure::Inconsistent);
            }
        }
        let mut declarations = HashMap::new();
        for d in &interface.declarations {
            if declarations.insert(names.key(&d.iri), d).is_some() {
                return Err(Failure::Inconsistent);
            }
        }
        let mut wires = HashMap::<usize, Vec<Link<'a>>>::new();
        for pair in &topology.pass_through {
            let input = names.key(&pair.input);
            let output = names.key(&pair.output);
            let a = declarations.get(&input).ok_or(Failure::Inconsistent)?;
            let b = declarations.get(&output).ok_or(Failure::Inconsistent)?;
            if a.direction != Dir::In || b.direction != Dir::Out {
                return Err(Failure::Inconsistent);
            }
            wires.entry(input).or_default().push(Link::Wire(&b.iri));
            wires.entry(output).or_default().push(Link::Wire(&a.iri));
        }
        let mut rows = BTreeMap::new();
        let mut owners = BTreeSet::new();
        let mut lowered = BTreeSet::new();
        for dto in &durable.declarations {
            let key = names.key(dto.key.as_str());
            let d = declarations.remove(&key).ok_or(Failure::Inconsistent)?;
            if dto.direction != d.direction || dto.links.len() != d.links.len() {
                return Err(Failure::Inconsistent);
            }
            let mut links = wires.remove(&key).unwrap_or_default();
            let mut missing = links.len();
            for id in &d.links {
                let index = id.0 as usize;
                let e = match interface.endpoints.get(index) {
                    Some(Some(e)) => e,
                    Some(None) => return Err(Failure::Inconsistent),
                    None => {
                        // Lowering appends connectors outside the original arena.
                        // No positional relationship between the two ends is needed.
                        if !lowered.insert(index) {
                            return Err(Failure::Inconsistent);
                        }
                        missing = missing.checked_sub(1).ok_or(Failure::Inconsistent)?;
                        continue;
                    }
                };
                let owner = *blocks
                    .get(&names.key(&e.owner))
                    .ok_or(Failure::Inconsistent)?;
                let block = &topology.blocks[owner];
                let (paths, expected) = match e.direction {
                    Dir::In => (&block.inputs, key),
                    Dir::Out => (&block.outputs, names.key(&e.iri)),
                };
                let path = paths.get(e.port).ok_or(Failure::Inconsistent)?;
                if e.direction != d.direction || names.key(path) != expected {
                    return Err(Failure::Inconsistent);
                }
                owners.insert(owner);
                links.push(Link::Child(e, owner));
            }
            if missing != 0 {
                return Err(Failure::Inconsistent);
            }
            // The durable projection maps a lowered connector to its opposite
            // declaration. Compare multisets independently of local ID order.
            let mut actual: Vec<_> = links.iter().map(|l| names.key(l.key().0)).collect();
            let mut expected: Vec<_> = dto.links.iter().map(|p| names.key(p.as_str())).collect();
            actual.sort_unstable();
            expected.sort_unstable();
            if actual != expected {
                return Err(Failure::Inconsistent);
            }
            links.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
            rows.insert(d.iri.as_ref(), links);
        }
        if !declarations.is_empty() || !wires.is_empty() {
            return Err(Failure::Inconsistent);
        }
        #[cfg(test)]
        let scanned = names.scanned;
        drop(names);
        let mut links = Self {
            blocks: topology.blocks,
            ports: BTreeMap::new(),
            vocabulary: BTreeMap::new(),
            rows,
            #[cfg(test)]
            scanned,
        };
        if view == View::Doc {
            let mut cache = Cache::default();
            for owner in owners {
                let block = &links.blocks[owner];
                let path = &block.class_iri;
                links
                    .ports
                    .insert(owner, cache.resolve(path, &block.params, &mut probe)?);
                links
                    .vocabulary
                    .entry(path.clone())
                    .or_insert_with(|| oce_vocab::class_vocab(path));
            }
        }
        Ok(links)
    }
    pub fn write(&self, w: &mut Writer, d: &Declaration, doc: bool) -> Result<()> {
        let rows = self.rows.get(d.iri.as_ref()).ok_or(Failure::Inconsistent)?;
        if !w.human {
            w.begin('[')?;
        }
        for &row in rows {
            if !w.human {
                w.item()?;
                w.begin('{')?;
            }
            match row {
                Link::Wire(peer) => {
                    if w.human {
                        w.write_str("    wire peer=")?;
                        w.string(peer)?;
                        w.write_char('\n')?;
                    } else {
                        w.text("kind", Some("wire"))?;
                        w.text("peer", Some(peer))?;
                    }
                }
                Link::Child(e, owner) => {
                    let block = &self.blocks[owner];
                    let side = match e.direction {
                        Dir::In => Side::Input,
                        Dir::Out => Side::Output,
                    };
                    let dir = super::direction(e.direction);
                    if w.human {
                        w.write_str("    endpoint ")?;
                        w.string(&e.iri)?;
                        w.write_str(" owner=")?;
                        w.string(&e.owner)?;
                        writeln!(w, " {dir}[{}]", e.port)?;
                    } else {
                        w.text("direction", Some(dir))?;
                        w.text("iri", Some(&e.iri))?;
                        w.text("kind", Some("endpoint"))?;
                        w.text("owner", Some(&e.owner))?;
                        w.field("port", &json!(e.port))?;
                    }
                    if doc {
                        let ports = self.ports.get(&owner).ok_or(Failure::Inconsistent)?;
                        let named = match e.direction {
                            Dir::In => &ports.inputs,
                            Dir::Out => &ports.outputs,
                        };
                        let name = &named.get(e.port).ok_or(Failure::Inconsistent)?.name;
                        let vocab = self
                            .vocabulary
                            .get(&block.class_iri)
                            .and_then(Option::as_ref);
                        if !w.human {
                            w.key("vocabulary")?;
                        }
                        vocabulary(w, &block.class_iri, name, side, vocab)?;
                    }
                }
            }
            if !w.human {
                w.end('}')?;
            }
        }
        if !w.human {
            w.end(']')?;
        }
        Ok(())
    }
}

fn notes(w: &mut Writer, vocab: Option<&ClassVocab<'_>>, subject: &str) -> Result<()> {
    let Some(v) = vocab else {
        return w.value(&json!(null));
    };
    w.begin('[')?;
    for note in v.notes_about(subject) {
        w.item()?;
        w.begin('{')?;
        w.text("kind", Some(note.kind.as_str()))?;
        w.text("subject", Some(&note.subject))?;
        w.text("text", Some(&note.text))?;
        w.end('}')?;
    }
    w.end(']')
}
fn vocabulary(
    w: &mut Writer,
    class: &str,
    port: &str,
    side: Side,
    vocab: Option<&ClassVocab<'_>>,
) -> Result<()> {
    let matched = vocab.and_then(|v| v.connector_of_port(side, port));
    let status = if vocab.is_none() {
        "missing-class"
    } else if matched.is_none() {
        "missing-connector"
    } else {
        "matched"
    };
    if w.human {
        w.write_str("    vocabulary ")?;
        w.string(class)?;
        w.write_str(" port=")?;
        w.string(port)?;
        write!(w, " {status} class_notes=")?;
    } else {
        w.begin('{')?;
        w.text("class", Some(class))?;
        w.key("class_notes")?;
    }
    notes(w, vocab, "")?;
    if w.human {
        w.write_char('\n')?;
    } else {
        w.key("connector")?;
    }
    if let Some((c, element)) = matched {
        let indices = match element {
            PortElement::Scalar => json!([]),
            PortElement::Vector(i) => json!([i]),
            PortElement::Matrix { row, col } => json!([row, col]),
        };
        let origin = match c.origin {
            TextOrigin::Generated => "generated",
            TextOrigin::Curated => "curated",
        };
        if w.human {
            w.write_str("      connector=")?;
            w.string(c.name)?;
            write!(w, " element={indices} origin={origin} ")?;
            w.string(c.description)?;
            w.write_str(" unit=")?;
            w.string(c.unit)?;
            w.write_str(" quantity=")?;
            w.string(c.quantity)?;
            w.write_str(" notes=")?;
            notes(w, vocab, c.name)?;
            w.write_char('\n')?;
        } else {
            w.begin('{')?;
            w.text("description", Some(c.description))?;
            w.field("element", &indices)?;
            w.text("name", Some(c.name))?;
            w.key("notes")?;
            notes(w, vocab, c.name)?;
            w.text("origin", Some(origin))?;
            w.text("quantity", Some(c.quantity))?;
            w.text("unit", Some(c.unit))?;
            w.end('}')?;
        }
    } else if !w.human {
        w.value(&json!(null))?;
    }
    if !w.human {
        w.text("port", Some(port))?;
        w.text("status", Some(status))?;
        w.end('}')?;
    }
    Ok(())
}
