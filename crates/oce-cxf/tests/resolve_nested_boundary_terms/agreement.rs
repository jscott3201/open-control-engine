//! Run nested agreement scenarios at the validation seam, after importer shape checks.
use super::{INNER_INPUT, INNER_OUTPUT, LEAF_OUTPUT, OUTER_INPUT, OUTER_OUTPUT, ROOT_INPUT};
use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};
use serde_json::Value as Json;

fn import(doc: &Json) -> Result<String, Vec<Diagnostic>> {
    let bytes = serde_json::to_vec(doc).unwrap();
    let (mut graph, report) =
        import_cxf(&bytes, &ResolveOptions::default()).map_err(|error| match error {
            CxfError::Validation { diagnostics, .. } => diagnostics,
            other => panic!("expected findings, got {other:?}"),
        })?;
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    let _ = oce_validate::unify_attributes(&mut graph).map_err(|error| {
        let mut diagnostics = error.diagnostics;
        for d in &mut diagnostics {
            if matches!(
                d.code,
                DiagCode::UnitQuantityMismatch | DiagCode::BoundMismatch
            ) {
                // Check the variable witness pair separately from the common diagnostic.
                let (prefix, sources) = d.message.rsplit_once(" requires agreement (").unwrap();
                let (a, b) = sources
                    .strip_suffix(')')
                    .unwrap()
                    .split_once(" and ")
                    .unwrap();
                assert_ne!(a, b);
                let term = prefix
                    .split_once("conflicting ")
                    .unwrap()
                    .1
                    .split_whitespace()
                    .next()
                    .unwrap();
                let key = format!("S231:{term}");
                for source in [a, b] {
                    assert!(
                        doc["@graph"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|n| n["@id"] == source && n.get(&key).is_some()),
                        "{d:?}"
                    );
                }
                *d = Diagnostic::error(d.code, prefix.to_owned())
                    .with_subject(d.subject.clone().unwrap());
            }
        }
        diagnostics
    })?;
    // Compare effective survivors independently of where a declaration came from.
    graph.signals.clear();
    Ok(format!("{graph:?}"))
}

pub(crate) fn loaded(doc: &Json) -> String {
    import(doc).unwrap_or_else(|error| panic!("expected a load: {error:?}"))
}

pub(crate) fn refusal(doc: &Json) -> Vec<Diagnostic> {
    import(doc).expect_err("expected a refusal")
}

pub(crate) fn mismatch(node: &str, term: &str, values: &str) -> Diagnostic {
    let subject = match node {
        INNER_INPUT | OUTER_INPUT => ROOT_INPUT,
        INNER_OUTPUT | OUTER_OUTPUT => LEAF_OUTPUT,
        _ => panic!("unknown nested port {node}"),
    };
    let values = values
        .split(", ")
        .map(
            |s| match s.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
                Some(value) => format!("\"{value}\""),
                None => s.to_owned(),
            },
        )
        .collect::<Vec<_>>()
        .join(", ");
    let code = if matches!(term, "min" | "max") {
        DiagCode::BoundMismatch
    } else {
        DiagCode::UnitQuantityMismatch
    };
    Diagnostic::error(
        code,
        format!(
            "connected cluster members declare conflicting {term} values [{values}]; §7.10 (R13.1)"
        ),
    )
    .with_subject(subject)
}
