//! Repository proof for one loaded CXF exchange. See docs/cxf-round-trip.md.

use oce_api::{
    ContentId, DiagCode, DomainKey, Engine, ExportReport, LoadedModel, MAX_CXF_BYTES, ValueType,
    resolved_model::InventoryDto, semantic::Endpoint,
};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::process::ExitCode;

#[derive(Debug, PartialEq, Eq)]
enum Failure {
    Read,
    Oversized,
    Load,
    Reload,
    EndpointLoss,
    Export,
    Partial,
    Unsupported,
    Root,
    Declaration,
    Records,
    Settings,
    Links,
    Driver,
    Endpoints,
    Connections,
    ContentId,
    Unstable,
    Write,
}

// No local IDs cross the load boundary. The facade projects links to original
// child IRIs or, for a lowered wire, the opposite root declaration's IRI.
struct Edition {
    inventory: InventoryDto,
    types: Vec<ValueType>,
    endpoints: Vec<Endpoint>,
    connections: Vec<(DomainKey, DomainKey)>,
    id: ContentId,
    bytes: Vec<u8>,
}

fn complete(report: ExportReport) -> Result<Vec<u8>, Failure> {
    report.complete().map_err(|_| Failure::Partial)?;
    Ok(report.bytes)
}

fn load(bytes: &[u8], refusal: Failure) -> Result<Edition, Failure> {
    let mut engine = Engine::new();
    let (_, loaded) = engine.load_cxf(bytes).map_err(|_| refusal)?;
    let id = engine.content_id().map_err(|_| Failure::ContentId)?;
    let bytes = complete(engine.export_cxf().map_err(|error| {
        if error
            .diagnostics()
            .iter()
            .any(|d| d.code == DiagCode::IoIdentityLoss)
        {
            Failure::EndpointLoss
        } else {
            Failure::Export
        }
    })?)?;
    edition(loaded, id, bytes)
}

fn edition(loaded: LoadedModel, id: ContentId, bytes: Vec<u8>) -> Result<Edition, Failure> {
    let source = loaded.interface.ok_or(Failure::Unsupported)?;
    let mut inventory = loaded.model.inventory.ok_or(Failure::Unsupported)?;
    let rows = &mut inventory.declarations;
    rows.sort_unstable_by(|a, b| a.key.as_str().cmp(b.key.as_str()));
    let mut declarations: Vec<_> = source.declarations.iter().collect();
    declarations.sort_unstable_by_key(|d| &d.iri);
    if inventory.root.as_str() != source.root.as_ref()
        || inventory.settings != source.io
        || rows.len() != declarations.len()
        || rows.windows(2).any(|pair| pair[0].key == pair[1].key)
    {
        return Err(Failure::Unsupported);
    }
    let mut types = Vec::with_capacity(rows.len());
    for (row, d) in rows.iter().zip(declarations) {
        if row.key.as_str() != d.iri.as_ref()
            || row.direction != d.direction
            || row.records != d.records
            || row.settings != d.io
            || row.links.len() != d.links.len()
            || !matches!(
                d.value_type,
                ValueType::Real | ValueType::Integer | ValueType::Boolean
            )
        {
            return Err(Failure::Unsupported);
        }
        types.push(d.value_type);
    }
    let mut endpoints: Vec<_> = source.endpoints.iter().flatten().cloned().collect();
    endpoints.sort_unstable_by(|a, b| a.iri.cmp(&b.iri));
    if endpoints.windows(2).any(|pair| pair[0].iri == pair[1].iri) {
        return Err(Failure::Unsupported);
    }
    let connections = loaded
        .model
        .connections
        .into_iter()
        .map(|c| (c.from_point, c.to_point))
        .collect();
    Ok(Edition {
        inventory,
        types,
        endpoints,
        connections,
        id,
        bytes,
    })
}

// One exact dictionary for the pair. Ranks are assigned in encounter order,
// never by hash iteration. Only the per-edition cache sees allocation addresses;
// both editions stay borrowed, so a cached view cannot be recycled.
#[derive(Default)]
struct Names<'a> {
    ranks: HashMap<&'a str, usize>,
    #[cfg(test)]
    lookup_bytes: usize,
    #[cfg(test)]
    edge_counts: Vec<(usize, usize, usize)>,
}

struct Edges {
    links: Vec<Vec<usize>>,
    drivers: Vec<Option<usize>>,
    owners: Vec<usize>,
    connections: Vec<(usize, usize)>,
}

impl<'a> Names<'a> {
    fn edges(&mut self, edition: &'a Edition) -> Edges {
        let rows = &edition.inventory.declarations;
        // Bound distinct names by references so growing the dictionary does
        // not rehash a long early entry as the fan-out grows.
        self.ranks.reserve(
            rows.iter()
                .map(|r| r.links.len() + usize::from(r.driver.is_some()))
                .sum::<usize>()
                + edition.endpoints.len()
                + 2 * edition.connections.len(),
        );
        let mut views = HashMap::new();
        let mut rank = |text: &'a str| {
            *views.entry((text.as_ptr(), text.len())).or_insert_with(|| {
                #[cfg(test)]
                {
                    self.lookup_bytes += text.len();
                }
                let next = self.ranks.len();
                *self.ranks.entry(text).or_insert(next)
            })
        };
        let mut links = Vec::with_capacity(rows.len());
        let mut drivers = Vec::with_capacity(rows.len());
        for row in rows {
            let mut targets: Vec<_> = row.links.iter().map(|k| rank(k.as_str())).collect();
            targets.sort_unstable();
            links.push(targets);
            drivers.push(row.driver.as_ref().map(|k| rank(k.as_str())));
        }
        let owners = edition.endpoints.iter().map(|e| rank(&e.owner)).collect();
        let mut connections: Vec<_> = edition
            .connections
            .iter()
            .map(|(a, b)| (rank(a.as_str()), rank(b.as_str())))
            .collect();
        connections.sort_unstable();
        #[cfg(test)]
        self.edge_counts.push((
            connections.len(),
            drivers.iter().flatten().count(),
            links.iter().map(Vec::len).sum(),
        ));
        Edges {
            links,
            drivers,
            owners,
            connections,
        }
    }
}

fn compare<'a>(
    first: &'a Edition,
    second: &'a Edition,
    names: &mut Names<'a>,
) -> Result<(), Failure> {
    let (a, b) = (&first.inventory, &second.inventory);
    if a.root != b.root {
        return Err(Failure::Root);
    }
    if a.settings != b.settings {
        return Err(Failure::Settings);
    }
    if a.declarations.len() != b.declarations.len() || first.types != second.types {
        return Err(Failure::Declaration);
    }
    for (x, y) in a.declarations.iter().zip(&b.declarations) {
        if x.key != y.key || x.direction != y.direction {
            return Err(Failure::Declaration);
        }
        if x.records != y.records {
            return Err(Failure::Records);
        }
        // Include roles, domains, explicit omission and even signed zero.
        let interval = |row: &oce_api::resolved_model::DeclarationDto| {
            row.settings?.trend.map(|t| t.interval.to_bits())
        };
        if x.settings != y.settings
            || interval(x) != interval(y)
            || x.domain != y.domain
            || x.required != y.required
            || x.receipt != y.receipt
            || x.listed != y.listed
        {
            return Err(Failure::Settings);
        }
    }
    let left = names.edges(first);
    let right = names.edges(second);
    if left.links != right.links {
        return Err(Failure::Links);
    }
    if left.drivers != right.drivers {
        return Err(Failure::Driver);
    }
    if left.owners != right.owners
        || first
            .endpoints
            .iter()
            .zip(&second.endpoints)
            .any(|(x, y)| x.iri != y.iri || x.direction != y.direction || x.port != y.port)
    {
        return Err(Failure::Endpoints);
    }
    if left.connections != right.connections {
        return Err(Failure::Connections);
    }
    if first.id != second.id {
        return Err(Failure::ContentId);
    }
    if first.bytes != second.bytes {
        return Err(Failure::Unstable);
    }
    Ok(())
}

fn run(input: impl Read, mut output: impl Write) -> Result<(), Failure> {
    let mut bytes = Vec::new();
    input
        .take(MAX_CXF_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Read)?;
    if bytes.len() > MAX_CXF_BYTES {
        return Err(Failure::Oversized);
    }
    let original = load(&bytes, Failure::Load)?;
    let reloaded = load(&original.bytes, Failure::Reload)?;
    compare(&original, &reloaded, &mut Names::default())?;
    output
        .write_all(&original.bytes)
        .and_then(|()| output.flush())
        .map_err(|_| Failure::Write)
}

fn main() -> ExitCode {
    match run(io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            let _ = writeln!(io::stderr().lock(), "loaded_exchange: {reason:?}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
