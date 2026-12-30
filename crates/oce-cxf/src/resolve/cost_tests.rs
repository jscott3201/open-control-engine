//! What an import costs on hostile documents, in counted work and never in time (issue #1456).
//!
//! Each test imports one document at two sizes and checks its verdict, that the work
//! ([`crate::work`]) stays within a bound linear in the document, and that it grows no faster than
//! the document does. The counts are the same on every run and every host, so a busy machine
//! cannot fail them.
//!
//! The size of a document is its items (the nodes and references it writes: every `@id` member)
//! and its bytes. The resolver reads each item in a fixed number of passes, so:
//!
//! - the texts looked up or copied are at most [`LOOKUPS_PER_ITEM`] an item;
//! - their bytes at most [`READS_PER_BYTE`] times the document's: a long IRI is read where it is
//!   written, never once per edge that shares it; and
//! - the walks through containers are at most the few a test derives from its document
//!   ([`Walks`]).
//!
//! The endpoints, edges, claims and hops visited an item depend on the shape of the document, so
//! each test bounds them by its own [`StepsPerItem`], less than twice what it measures.
//!
//! The documents are the ones of the integration tests `resolve_inactive_edges`,
//! `resolve_same_composite_relations` and `resolve_composite_orientation`, at a hostile size. The
//! tests sit here because the counters exist in this crate's own test build only.

use oce_diag::{DiagCode, Diagnostic};
use serde_json::{Value, json};

use crate::work::{Counts, counted_within};
use crate::{CxfError, ResolveOptions, import_cxf};

#[path = "../../tests/derived_output_documents.rs"]
mod derived_output_documents;
#[path = "../../tests/inactive_documents.rs"]
mod inactive_documents;

use inactive_documents::*;

mod authored_source_fanout;
mod inactive_fanout;
mod same_composite_relations;
mod skipped_source_fanout;

/// The texts one import looks up or copies for each item of its document, at most. The most any
/// test here counts is 10.3, for 20,000 disabled drivers of one nested input.
const LOOKUPS_PER_ITEM: usize = 12;

/// How many times one import reads each byte of its document, at most. The most any test here
/// counts is 10.6, for an authored source with a one-mebibyte `@id`.
const READS_PER_BYTE: usize = 12;

/// The walks an import may start beside those a test accounts for: the few relations and claims
/// each document holds whatever its size.
const OTHER_WALKS: usize = 16;

/// The padding of a long IRI and the number of edges authored on it, at two sizes: both grow
/// fourfold, so work that reads the IRI once per edge grows sixteenfold. The larger is one
/// mebibyte on 65,535 edges, one below the boundary walk's limit of examined targets.
const LONG_FANOUTS: [(usize, usize); 2] = [(1 << 18, 16_383), (1 << 20, 65_535)];

/// The walks through containers a document costs: each of `walkers` nodes or relations is walked
/// at least once and at most `each` times.
#[derive(Clone, Copy, Debug)]
struct Walks {
    walkers: usize,
    each: usize,
}

impl Walks {
    /// No walk but the fixed few ([`OTHER_WALKS`]).
    const FIXED: Self = Self {
        walkers: 0,
        each: 0,
    };

    fn new(walkers: usize, each: usize) -> Self {
        Self { walkers, each }
    }
}

/// The endpoints, edges, claims and hops one import visits for each item of its document, at most.
/// Each use says the most its test measures, rounded up from it to less than twice, so work done
/// twice does not fit.
#[derive(Clone, Copy, Debug)]
struct StepsPerItem(usize);

/// What one import cost, with the size of its document.
#[derive(Clone, Copy, Debug)]
struct Cost {
    items: usize,
    size: usize,
    counts: Counts,
}

/// Run `import` on the document written in `bytes`, its work held to the bounds of the module
/// documentation: it panics as soon as a count passes one.
fn counted<R>(
    bytes: &[u8],
    walks: Walks,
    steps: StepsPerItem,
    import: impl FnOnce(&[u8]) -> R,
) -> (R, Cost) {
    let text = std::str::from_utf8(bytes).expect("a JSON document is text");
    let items = text.matches("\"@id\":").count();
    let most_walks = walks.walkers * walks.each + OTHER_WALKS;
    let budget = Counts {
        lookups: LOOKUPS_PER_ITEM * items,
        bytes: READS_PER_BYTE * bytes.len(),
        steps: steps.0 * items,
        walks: most_walks,
    };
    let (result, counts) = counted_within(budget, || import(bytes));
    // Lost counters would hold any bound: each item is read at least once, each walker walked at
    // least once, and at least one endpoint, edge or claim visited for every two items.
    assert!(
        counts.lookups >= items && counts.walks >= walks.walkers && counts.steps * 2 >= items,
        "work is missing from {counts:?}: {items} items, {walks:?}"
    );
    let size = bytes.len();
    (
        result,
        Cost {
            items,
            size,
            counts,
        },
    )
}

/// What an import of `graph` produced and cost.
fn counted_import(graph: Vec<Value>, walks: Walks, steps: StepsPerItem) -> (Outcome, Cost) {
    let bytes = serde_json::to_vec(&document(graph)).expect("serialize");
    counted(&bytes, walks, steps, import_bytes)
}

/// The refusal of the document written in `bytes`, and what its import cost.
fn counted_refusal(
    bytes: &[u8],
    walks: Walks,
    steps: StepsPerItem,
    label: &str,
) -> (Vec<Diagnostic>, Cost) {
    let (result, cost) = counted(bytes, walks, steps, |bytes| {
        import_cxf(bytes, &ResolveOptions::default())
    });
    match result {
        Err(CxfError::Validation { diagnostics, .. }) => (diagnostics, cost),
        Ok(_) => panic!("{label}: the document must be refused"),
        Err(error) => panic!("{label}: unexpected import error: {error:?}"),
    }
}

/// Assert that the work grew no faster than the document from the first import to the second, to
/// within a tenth: a document four times the size costs at most 4.4 times the work, where work
/// quadratic in it would cost sixteen times.
fn assert_linear([small, large]: [Cost; 2]) {
    assert!(small.items < large.items && small.size < large.size);
    for (what, small_work, large_work, small_size, large_size) in [
        (
            "texts read",
            small.counts.lookups,
            large.counts.lookups,
            small.items,
            large.items,
        ),
        (
            "bytes read",
            small.counts.bytes,
            large.counts.bytes,
            small.size,
            large.size,
        ),
        (
            "steps",
            small.counts.steps,
            large.counts.steps,
            small.items,
            large.items,
        ),
        (
            "walks",
            small.counts.walks,
            large.counts.walks,
            small.items,
            large.items,
        ),
    ] {
        assert!(
            large_work * small_size * 10 <= small_work * large_size * 11,
            "{what} grew from {small_work} to {large_work} on a document that grew from \
             {small_size} to {large_size}"
        );
    }
}
