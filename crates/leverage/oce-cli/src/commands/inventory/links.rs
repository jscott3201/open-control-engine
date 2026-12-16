//! Exact pre-elision endpoint identities, pass-through peers and configured port names.
use super::{Failure, Result, View, Writer};
use oce_api::{
    ClassPorts, ClassPortsBudget, ClassPortsError, Topology, TopologyBlock, Value,
    semantic::{Declaration, Dir, Endpoint, Interface},
};
use oce_vocab::{ClassVocab, PortElement, Side, TextOrigin};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    rc::Rc,
    sync::Arc,
};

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
        ConstructedWordsExceeded { attempted, limit } => (
            "constructed-words-exceeded",
            format!("constructed words: attempted {attempted}, limit {limit}"),
        ),
        ScalarPortsExceeded { attempted, limit } => (
            "scalar-ports-exceeded",
            format!("resolved scalar ports: attempted {attempted}, limit {limit}"),
        ),
        UnknownClass { .. } => ("unknown-class", "unknown class".into()),
        InvalidParameters { .. } => ("invalid-parameters", "invalid parameters".into()),
        NameCollision { .. } => ("name-collision", "port name collision".into()),
        Unresolvable { .. } => ("unresolvable", "unresolvable port".into()),
        _ => return Failure::Inconsistent,
    };
    Failure::Ports(
        cause,
        format!("{detail}; inspect with oce points --all <file>"),
    )
}

pub(super) struct Links {
    blocks: BTreeMap<Arc<str>, TopologyBlock>,
    ports: BTreeMap<Arc<str>, Rc<ClassPorts>>,
    vocabulary: BTreeMap<Arc<str>, Option<ClassVocab<'static>>>,
    wires: BTreeMap<(bool, Arc<str>), Vec<Arc<str>>>,
}
enum Link<'a> {
    Child(&'a Endpoint),
    Wire(&'a str),
}
impl Link<'_> {
    fn key(&self) -> (&str, bool, &str, bool, usize) {
        match self {
            Self::Child(e) => (&e.iri, false, &e.owner, e.direction == Dir::Out, e.port),
            Self::Wire(peer) => (peer, true, "", false, 0),
        }
    }
}
impl Links {
    pub fn new(topology: Topology, interface: &Interface, view: View) -> Result<Self> {
        let mut budget = ClassPortsBudget::default();
        Self::with_probe(topology, interface, view, |c, p| budget.resolve(c, p))
    }

    fn with_probe(
        topology: Topology,
        interface: &Interface,
        view: View,
        mut probe: impl FnMut(
            &str,
            &[(&str, Value)],
        ) -> std::result::Result<ClassPorts, ClassPortsError>,
    ) -> Result<Self> {
        let mut links = Self {
            blocks: BTreeMap::new(),
            ports: BTreeMap::new(),
            vocabulary: BTreeMap::new(),
            wires: BTreeMap::new(),
        };
        for block in topology.blocks {
            if links
                .blocks
                .insert(block.instance_path.clone(), block)
                .is_some()
            {
                return Err(Failure::Inconsistent);
            }
        }
        for pair in topology.pass_through {
            links
                .wires
                .entry((false, pair.input.clone()))
                .or_default()
                .push(pair.output.clone());
            links
                .wires
                .entry((true, pair.output))
                .or_default()
                .push(pair.input);
        }
        if view == View::Doc {
            let mut owners = BTreeSet::new();
            for d in &interface.declarations {
                for id in &d.links {
                    if let Some(Some(e)) = interface.endpoints.get(id.0 as usize) {
                        owners.insert(&e.owner);
                    }
                }
            }
            let mut cache = Cache::default();
            for owner in owners {
                let block = links.blocks.get(owner).ok_or(Failure::Inconsistent)?;
                let path = &block.class_iri;
                links.ports.insert(
                    owner.clone(),
                    cache.resolve(path, &block.params, &mut probe)?,
                );
                links
                    .vocabulary
                    .entry(path.clone())
                    .or_insert_with(|| oce_vocab::class_vocab(path));
            }
        }
        Ok(links)
    }
    pub fn write(
        &self,
        w: &mut Writer,
        interface: &Interface,
        d: &Declaration,
        doc: bool,
    ) -> Result<()> {
        let mut rows = Vec::with_capacity(d.links.len());
        for id in &d.links {
            if let Some(Some(e)) = interface.endpoints.get(id.0 as usize) {
                rows.push(Link::Child(e));
            }
        }
        if let Some(peers) = self.wires.get(&(d.direction == Dir::Out, d.iri.clone())) {
            rows.extend(peers.iter().map(|p| Link::Wire(p)));
        }
        if rows.len() != d.links.len() {
            return Err(Failure::Inconsistent);
        }
        rows.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
        if !w.human {
            w.begin('[')?;
        }
        for row in rows {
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
                Link::Child(e) => {
                    let block = self.blocks.get(&e.owner).ok_or(Failure::Inconsistent)?;
                    let (side, paths, expected) = match e.direction {
                        Dir::In => (Side::Input, &block.inputs, &d.iri),
                        Dir::Out => (Side::Output, &block.outputs, &e.iri),
                    };
                    if d.direction != e.direction || paths.get(e.port) != Some(expected) {
                        return Err(Failure::Inconsistent);
                    }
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
                        let ports = self.ports.get(&e.owner).ok_or(Failure::Inconsistent)?;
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
