//! The document layout and canonical writer (authoring note, "Layout" and "Writer").
//!
//! Fixed layout: the root, ending in the translation-software label (`S231:translationSoftware`,
//! `S231:translationSoftwareVersion`; OBC §8.4); the sequence parameters in authored order; each
//! block in authored order, followed by its parameter nodes in authored order and then its port
//! nodes, inputs then outputs, in catalog order; then the boundary inputs, then the boundary
//! outputs, each in authored order. `isConnectedTo` hangs on the source node with its targets in
//! authored connection order. Nothing is sorted. Each node kind has one fixed key order; relation
//! lists are always arrays (decision 17) and an empty relation is left out. The bytes come from
//! the crate's canonical JSON writer: two-space indentation, one entry per line, ASCII-only with
//! `\uXXXX` escapes, one trailing newline.

use std::collections::BTreeMap;

use oce_api::ClassPorts;

use crate::json::Json;
use crate::model::{Bound, Boundary, Endpoint, PortBounds, Sequence, SignalType};
use crate::validate::{Anchor, Findings, INVALID_GUARD};

use super::EmitError;
use super::iri::{
    S231_IRI, S231_PREFIX, Scheme, TRANSLATION_SOFTWARE, TRANSLATION_SOFTWARE_KEY,
    TRANSLATION_SOFTWARE_VERSION, TRANSLATION_SOFTWARE_VERSION_KEY, class_iri,
};
use super::params::{
    ParamNode, block_parameters, bound_value, sequence_data_type, sequence_value, signal_data_type,
};

fn reference(iri: &str) -> Json {
    Json::obj([("@id", Json::str(iri))])
}

fn references(iris: &[String]) -> Json {
    Json::Arr(iris.iter().map(|iri| reference(iri)).collect())
}

/// Push `key: [refs]` when `iris` is non-empty.
fn relation(entries: &mut Vec<(String, Json)>, key: &str, iris: &[String]) {
    if !iris.is_empty() {
        entries.push((key.to_owned(), references(iris)));
    }
}

fn write_guard(
    entries: &mut Vec<(String, Json)>,
    guard: Option<&str>,
    name: &str,
    anchor: Anchor,
) -> Result<(), EmitError> {
    if let Some(guard) = guard {
        let qualified =
            crate::guard::translate(guard, crate::guard::Spelling::Author, &|_| Ok(None)).map_err(
                |detail| {
                    let mut findings = Findings::default();
                    findings.error(anchor, INVALID_GUARD, name, detail);
                    EmitError::Invalid {
                        findings: findings.finish(),
                    }
                },
            )?;
        entries.push(("S231:isConditionalComponent".into(), Json::boolean(true)));
        entries.push(("S231:conditionalExpression".into(), Json::str(&qualified)));
    }
    Ok(())
}

fn write_bounds(
    entries: &mut Vec<(String, Json)>,
    signal: SignalType,
    min: Option<Bound>,
    max: Option<Bound>,
) {
    for (key, bound) in [("S231:min", min), ("S231:max", max)] {
        if let Some(bound) = bound {
            entries.push((key.to_owned(), bound_value(signal, bound)));
        }
    }
}

/// The IRI an endpoint names.
fn endpoint_iri(scheme: &Scheme, endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Boundary(name) => scheme.local(name.as_str()),
        Endpoint::Port { block, port } => scheme.member(block.as_str(), port.as_str()),
    }
}

/// Write the document. `ports[i]` is block `i`'s resolved interface; a block without one gets
/// no port nodes (only the stage-1 bypass emits such a block).
pub(super) fn document(
    sequence: &Sequence,
    scheme: &Scheme,
    ports: &[Option<ClassPorts>],
) -> Result<String, EmitError> {
    let mut targets: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut sources: Vec<String> = Vec::new();
    for connection in &sequence.connections {
        let source = endpoint_iri(scheme, &connection.source);
        let list = targets.entry(source.clone()).or_insert_with(|| {
            sources.push(source);
            Vec::new()
        });
        list.push(endpoint_iri(scheme, &connection.target));
    }
    let mut graph: Vec<Json> = Vec::new();
    let mut io = oce_api::engineering::IoBudget::default();
    let mut written = 0;
    let mut root_node = root(sequence, scheme);
    write_io(
        &mut root_node,
        sequence.io.as_ref().map(|s| io.encode_root(s)).transpose(),
        &mut written,
        Anchor::Sequence,
        "sequence",
        scheme.root(),
    )?;
    graph.push(root_node);
    for param in &sequence.params {
        graph.push(Json::Obj(vec![
            (
                "@id".to_owned(),
                Json::str(&scheme.local(param.name.as_str())),
            ),
            ("@type".to_owned(), Json::str("S231:Parameter")),
            (
                "S231:isOfDataType".to_owned(),
                reference(&sequence_data_type(&param.value_type, &param.value)),
            ),
            (
                "S231:value".to_owned(),
                sequence_value(&param.value_type, &param.value),
            ),
        ]));
    }
    for (index, block) in sequence.blocks.iter().enumerate() {
        let block_name = block.name.as_str();
        let params = block_parameters(block);
        let resolved = ports.get(index).and_then(Option::as_ref);
        let port_iris = |side: fn(&ClassPorts) -> &Vec<oce_api::ClassPort>| -> Vec<String> {
            resolved.map_or_else(Vec::new, |p| {
                side(p)
                    .iter()
                    .map(|port| scheme.member(block_name, &port.name))
                    .collect()
            })
        };
        let inputs = port_iris(|p| &p.inputs);
        let outputs = port_iris(|p| &p.outputs);
        let mut entries = vec![
            ("@id".to_owned(), Json::str(&scheme.local(block_name))),
            ("@type".to_owned(), Json::str(&class_iri(&block.class_path))),
        ];
        write_guard(
            &mut entries,
            block.guard.as_deref(),
            block_name,
            Anchor::Block(index, None),
        )?;
        let param_iris: Vec<String> = params
            .iter()
            .map(|p| scheme.member(block_name, &p.local))
            .collect();
        relation(&mut entries, "S231:hasParameter", &param_iris);
        relation(&mut entries, "S231:hasInput", &inputs);
        relation(&mut entries, "S231:hasOutput", &outputs);
        graph.push(Json::Obj(entries));
        for (param, iri) in params.into_iter().zip(&param_iris) {
            graph.push(param_node(param, iri));
        }
        if let Some(resolved) = resolved {
            let overrides: BTreeMap<_, _> =
                block.ports.iter().map(|p| (p.name.as_str(), p)).collect();
            for (side, ports, iris) in [
                ("Input", &resolved.inputs, &inputs),
                ("Output", &resolved.outputs, &outputs),
            ] {
                for (port, iri) in ports.iter().zip(iris) {
                    graph.push(port_node(
                        iri,
                        side,
                        SignalType::from_port(port.kind),
                        overrides.get(port.name.as_str()).copied(),
                        targets.remove(iri),
                    ));
                }
            }
        }
    }
    let mut budget = oce_api::semantic::RecordBudget::default();
    for (side, boundaries) in [("Input", &sequence.inputs), ("Output", &sequence.outputs)] {
        for (i, boundary) in boundaries.iter().enumerate() {
            let iri = scheme.local(boundary.name.as_str());
            let at = if side == "Input" {
                Anchor::Input(i)
            } else {
                Anchor::Output(i)
            };
            let mut node =
                boundary_node(&mut budget, &iri, side, boundary, at, targets.remove(&iri))?;
            let dir = if side == "Input" {
                crate::Dir::In
            } else {
                crate::Dir::Out
            };
            write_io(
                &mut node,
                boundary.io_json(dir, &mut io),
                &mut written,
                at,
                boundary.name.as_str(),
                &iri,
            )?;
            graph.push(node);
        }
    }
    // Connections whose source names no emitted node (only the stage-1 bypass writes one): a
    // bare node carrying the relation, in first-authored order, so the engine judges it.
    for source in sources {
        if let Some(list) = targets.remove(&source) {
            graph.push(Json::Obj(vec![
                ("@id".to_owned(), Json::str(&source)),
                ("S231:isConnectedTo".to_owned(), references(&list)),
            ]));
        }
    }
    let document = Json::Obj(vec![
        (
            "@context".to_owned(),
            Json::obj([(S231_PREFIX, Json::str(S231_IRI))]),
        ),
        ("@graph".to_owned(), Json::Arr(graph)),
    ]);
    Ok(document.to_document())
}

fn write_io(
    node: &mut Json,
    settings: Result<Option<String>, oce_api::engineering::IoError>,
    written: &mut usize,
    at: Anchor,
    subject: &str,
    iri: &str,
) -> Result<(), EmitError> {
    // SourceMap indexes the authored path; the fault identifies the emitted node.
    let refuse = |e| {
        let mut findings = Findings::default();
        let fault = crate::IoFault::new(iri, e);
        findings.evidence(
            at,
            subject.into(),
            crate::EvidenceError::Io { source: fault },
        );
        EmitError::Invalid {
            findings: findings.finish(),
        }
    };
    if let (Json::Obj(entries), Some(raw)) = (node, settings.map_err(refuse)?) {
        let size = crate::json::wire_string_len(&raw);
        *written += size;
        if size > oce_api::engineering::MAX_SUBJECT || *written > oce_api::engineering::MAX_TOTAL {
            return Err(refuse(oce_api::engineering::IoError::new(
                crate::IoFaultKind::Limit,
                "bytes",
            )));
        }
        entries.push((oce_api::engineering::PROPERTY.into(), Json::Str(raw)));
    }
    Ok(())
}

fn root(sequence: &Sequence, scheme: &Scheme) -> Json {
    let names = |iter: &mut dyn Iterator<Item = &str>| -> Vec<String> {
        iter.map(|name| scheme.local(name)).collect()
    };
    let mut entries = vec![
        ("@id".to_owned(), Json::str(scheme.root())),
        ("@type".to_owned(), Json::str("S231:Block")),
    ];
    relation(
        &mut entries,
        "S231:hasParameter",
        &names(&mut sequence.params.iter().map(|p| p.name.as_str())),
    );
    relation(
        &mut entries,
        "S231:hasInput",
        &names(&mut sequence.inputs.iter().map(|b| b.name.as_str())),
    );
    relation(
        &mut entries,
        "S231:hasOutput",
        &names(&mut sequence.outputs.iter().map(|b| b.name.as_str())),
    );
    relation(
        &mut entries,
        "S231:containsBlock",
        &names(&mut sequence.blocks.iter().map(|b| b.name.as_str())),
    );
    // The translation-software label (OBC §8.4): provenance the importers never read back.
    entries.push((
        TRANSLATION_SOFTWARE_KEY.to_owned(),
        Json::str(TRANSLATION_SOFTWARE),
    ));
    entries.push((
        TRANSLATION_SOFTWARE_VERSION_KEY.to_owned(),
        Json::str(TRANSLATION_SOFTWARE_VERSION),
    ));
    Json::Obj(entries)
}

fn param_node(param: ParamNode, iri: &str) -> Json {
    let mut entries = vec![
        ("@id".to_owned(), Json::str(iri)),
        ("@type".to_owned(), Json::str("S231:Parameter")),
    ];
    if let Some(data_type) = &param.data_type {
        entries.push(("S231:isOfDataType".to_owned(), reference(data_type)));
    }
    if let Some(dimensions) = &param.dimensions {
        let spelled: Vec<String> = dimensions.iter().map(ToString::to_string).collect();
        entries.push(("S231:isArray".to_owned(), Json::boolean(true)));
        entries.push((
            "S231:numberDimensions".to_owned(),
            Json::integer(i64::try_from(dimensions.len()).unwrap_or(i64::MAX)),
        ));
        entries.push((
            "S231:sizeOfDimensions".to_owned(),
            Json::str(&format!("({})", spelled.join(", "))),
        ));
    }
    entries.push(("S231:value".to_owned(), param.value));
    Json::Obj(entries)
}

fn port_node(
    iri: &str,
    side: &str,
    signal: SignalType,
    bounds: Option<&PortBounds>,
    connected: Option<Vec<String>>,
) -> Json {
    let kind = signal.as_str();
    let mut entries = vec![
        ("@id".to_owned(), Json::str(iri)),
        ("@type".to_owned(), Json::str(&format!("S231:{kind}{side}"))),
        (
            "S231:isOfDataType".to_owned(),
            reference(&format!("S231:{kind}")),
        ),
    ];
    if let Some(bounds) = bounds {
        write_bounds(&mut entries, signal, bounds.min, bounds.max);
    }
    if let Some(list) = connected {
        entries.push(("S231:isConnectedTo".to_owned(), references(&list)));
    }
    Json::Obj(entries)
}

fn boundary_node(
    budget: &mut oce_api::semantic::RecordBudget,
    iri: &str,
    side: &str,
    boundary: &Boundary,
    at: Anchor,
    connected: Option<Vec<String>>,
) -> Result<Json, EmitError> {
    let kind = boundary.value_type.as_str();
    let mut entries = vec![
        ("@id".to_owned(), Json::str(iri)),
        ("@type".to_owned(), Json::str(&format!("S231:{kind}{side}"))),
        (
            "S231:isOfDataType".to_owned(),
            reference(signal_data_type(boundary.value_type)),
        ),
    ];
    write_guard(
        &mut entries,
        boundary.guard.as_deref(),
        boundary.name.as_str(),
        at,
    )?;
    let attributes = [
        ("S231:unit", boundary.unit.as_ref()),
        ("S231:quantity", boundary.quantity.as_ref()),
        ("S231:displayUnit", boundary.display_unit.as_ref()),
    ];
    for (key, value) in attributes {
        if let Some(value) = value {
            entries.push((key.to_owned(), Json::str(value)));
        }
    }
    if let Some(array) = budget.encode(&boundary.records).map_err(|e| {
        let mut findings = Findings::default();
        findings.evidence(
            at,
            boundary.name.to_string(),
            crate::EvidenceError::Record {
                source: crate::RecordFault::new(iri.to_owned(), e),
            },
        );
        EmitError::Invalid {
            findings: findings.finish(),
        }
    })? {
        entries.push((oce_api::semantic::PROPERTY.to_owned(), Json::str(&array)));
    }
    // Bounds after `displayUnit` (importer note, "Bounds on boundary declarations").
    write_bounds(
        &mut entries,
        boundary.value_type,
        boundary.min,
        boundary.max,
    );
    if let Some(list) = connected {
        entries.push(("S231:isConnectedTo".to_owned(), references(&list)));
    }
    Ok(Json::Obj(entries))
}
