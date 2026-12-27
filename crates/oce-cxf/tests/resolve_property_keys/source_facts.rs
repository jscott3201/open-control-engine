//! Source evidence for equivalent property spellings and explicitly absent values.
use super::*;

/// Respelling can reorder properties and reserialize JSON. Compare every endpoint's
/// field/value multiset, keeping multiplicity, explicit nulls and all model facts.
pub(crate) fn resolved(mut graph: ModelGraph, diagnostics: &[Diagnostic]) -> String {
    for endpoint in graph.signals.iter_mut().flatten() {
        for source in &mut endpoint.declarations {
            source.key = source.field.into();
            source.token = serde_json::from_str::<Json>(&source.token)
                .unwrap()
                .to_string()
                .into();
        }
        endpoint
            .declarations
            .sort_by(|a, b| (a.field, &a.token).cmp(&(b.field, &b.token)));
    }
    format!("ok {graph:?}\n{diagnostics:?}")
}

/// What an import of `doc` gives, a refusal included, as text to compare.
pub(crate) fn outcome(doc: &[u8]) -> String {
    match import_cxf(doc, &ResolveOptions::default()) {
        Ok((graph, report)) => resolved(graph, &report.diagnostics),
        Err(error) => format!("err {error:?}"),
    }
}

pub(super) fn key<'a>(graph: &'a ModelGraph, term: &str) -> &'a str {
    let source = graph
        .signals
        .iter()
        .flatten()
        .find(|e| &*e.iri == SOURCE_PORT)
        .unwrap()
        .declarations
        .iter()
        .find(|s| s.field == term)
        .unwrap();
    &source.key
}

#[test]
fn an_explicit_null_is_retained_only_as_source_evidence() {
    let mut doc = fixture();
    node_mut(&mut doc, SOURCE_PORT).insert("S231:nominal".into(), Json::Null);
    let (mut graph, report) = import_cxf(&bytes(&doc), &ResolveOptions::default()).unwrap();
    let endpoint = graph
        .signals
        .iter_mut()
        .flatten()
        .find(|e| &*e.iri == SOURCE_PORT)
        .unwrap();
    let index = endpoint
        .declarations
        .iter()
        .position(|s| s.field == "nominal")
        .unwrap();
    let source = endpoint.declarations.remove(index);
    assert_eq!((&*source.key, &*source.token), ("S231:nominal", "null"));
    let port = &graph.connectors[endpoint.connector.unwrap().0 as usize];
    assert_eq!(port.attrs.as_real().unwrap().nominal, None);
    assert_eq!(
        resolved(graph, &report.diagnostics),
        outcome(&bytes(&fixture()))
    );
}
