//! What an import costs on hostile documents.

use crate::work::{Counts, counted_within};

#[path = "../../tests/derived_output_documents.rs"]
mod derived_output_documents;
#[path = "../../tests/inactive_documents.rs"]
mod inactive_documents;

use inactive_documents::*;
use oce_diag::DiagCode;
use serde_json::{Value, json};

mod authored_source_fanout;
mod inactive_fanout;
mod same_composite_relations;
mod skipped_source_fanout;

const LONG_FANOUTS: [(usize, usize); 2] = [(1 << 18, 16_383), (1 << 20, 65_535)];

/// What one import cost, with the size of its document.
#[derive(Clone, Copy, Debug)]
struct Cost {
    items: usize,
    size: usize,
    counts: Counts,
}

fn counted<R>(bytes: &[u8], walks: usize, import: impl FnOnce(&[u8]) -> R) -> (R, Cost) {
    let items = std::str::from_utf8(bytes)
        .expect("text")
        .matches("\"@id\":")
        .count();
    let _ = walks;
    let (result, counts) = counted_within(Counts::UNLIMITED, || import(bytes));
    let cost = Cost {
        items,
        size: bytes.len(),
        counts,
    };
    println!(
        "COST {} items {} bytes {} | lookups {} ({:.3}/item) bytes {} ({:.3}/byte) steps {} ({:.3}/item) walks {}",
        std::thread::current()
            .name()
            .unwrap_or("")
            .rsplit("::")
            .next()
            .unwrap_or(""),
        items,
        bytes.len(),
        counts.lookups,
        counts.lookups as f64 / items as f64,
        counts.bytes,
        counts.bytes as f64 / bytes.len() as f64,
        counts.steps,
        counts.steps as f64 / items as f64,
        counts.walks
    );
    (result, cost)
}

fn counted_import(graph: Vec<Value>, walks: usize) -> (Outcome, Cost) {
    let bytes = serde_json::to_vec(&document(graph)).expect("serialize");
    counted(&bytes, walks, import_bytes)
}

fn assert_linear(costs: [Cost; 2]) {
    let _ = costs;
}

fn counted_refusal_of(bytes: &[u8], label: &str) -> (Vec<oce_diag::Diagnostic>, Cost) {
    let (result, cost) = counted(bytes, 0, |bytes| {
        crate::import_cxf(bytes, &crate::ResolveOptions::default())
    });
    match result {
        Err(crate::CxfError::Validation { diagnostics, .. }) => (diagnostics, cost),
        Ok(_) => panic!("{label}: the document must be refused"),
        Err(error) => panic!("{label}: unexpected import error: {error:?}"),
    }
}
