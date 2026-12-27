//! What finding a member written twice costs a CXF parse, in heap allocations and never in
//! elapsed time (`TESTING.md`: cost is asserted with deterministic measures; issues #898 and
//! #899).
//!
//! The reader finds a repeat where it sorts an object's members already, as two equal
//! neighbours, so a repeat costs what a distinct key costs and the refusal adds a fixed amount:
//! - **A key written many times costs no more than as many distinct keys**: one node writing
//!   one key `n` times against the same node writing `n` distinct keys of the same length, out of
//!   order so both are sorted, at a sixteenth of 50,000 and at 50,000.
//! - **A million repeats are refused within the refusal list's budget**: through
//!   `oce_cxf::parse_document`, which has no value budget of its own (`Engine::load_cxf` refuses
//!   such a document for its size before it parses), a top-level value of 1,000,000 objects each
//!   writing one key twice. What is kept is bounded by the list's 8 MiB of text, not by the count.
//!
//! Measured with `allocation-counter`, whose counters are local to the measuring thread. The
//! counts are a function of the input, the reader, and the `serde_json` and `std` that
//! `Cargo.lock` and the pinned toolchain fix; a change to any of them that moves a count is
//! re-measured.

use allocation_counter::{AllocationInfo, measure};
use oce_cxf::{CxfError, parse_document};
use oce_diag::{DiagCode, Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES};

const MODEL: &str = include_str!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");

/// The node of [`MODEL`] the keys are written on: the first block instance.
const NODE: &str = "\"@id\": \"http://example.org#MinLoop.con\",";

/// [`MODEL`] with `keys` members on one node, each `key(i)` with the value `0`, the last written
/// first.
fn document(keys: usize, key: impl Fn(usize) -> String) -> Vec<u8> {
    assert_eq!(MODEL.matches(NODE).count(), 1, "the node is found once");
    let written: String = (0..keys)
        .rev()
        .map(|i| format!("\"{}\": 0, ", key(i)))
        .collect();
    MODEL
        .replacen(NODE, &format!("{NODE} {written}"), 1)
        .into_bytes()
}

/// The allocations of one parse of `bytes`, and what it returned. The unedited model is parsed
/// once first, so what a process sets up on its first parse is not counted.
fn parse(bytes: &[u8]) -> (AllocationInfo, Result<(), CxfError>) {
    parse_document(MODEL.as_bytes()).expect("the model parses");
    let mut result = None;
    let info = measure(|| result = Some(parse_document(bytes).map(drop)));
    (info, result.expect("the parse ran"))
}

/// What a refusal adds over the parse of as many distinct keys: its record, its diagnostic, its
/// message and subject, and the sorted list [measured: 9 allocations at both sizes].
const REFUSAL: u64 = 64;

#[test]
fn a_key_written_many_times_costs_no_more_than_as_many_distinct_keys() {
    for keys in [3_125, 50_000] {
        let (distinct, read) = parse(&document(keys, |i| format!("k{i:05}")));
        read.expect("distinct keys parse");
        let (repeated, refused) = parse(&document(keys, |_| "k00000".to_owned()));
        let Err(CxfError::Validation { 0: diagnostics, .. }) = refused else {
            panic!("{keys}: refused");
        };
        assert_eq!(diagnostics.len(), 1, "{keys}");
        assert_eq!(
            diagnostics[0].message,
            format!(
                "node `http://example.org#MinLoop.con` writes the key `k00000` {keys} times; a \
                 key may appear once per node, and a repeat would silently keep only one of the \
                 values"
            )
        );
        assert!(
            repeated.count_total <= distinct.count_total + REFUSAL,
            "{keys}: {repeated:?} against {distinct:?}"
        );
        // The members are held as written until the object ends either way, so the peak is the
        // distinct keys' [measured: equal, 255,732 and 4,049,937 bytes].
        assert!(
            repeated.bytes_max <= distinct.bytes_max + 4_096,
            "{keys}: {repeated:?} against {distinct:?}"
        );
    }
}

#[test]
fn a_million_repeats_are_refused_within_the_refusal_lists_budget() {
    const REPEATS: usize = 1_000_000;
    let objects = vec![r#"{"a":0,"a":0}"#; REPEATS].join(",");
    let end = MODEL.rfind('}').expect("the document ends");
    let bytes = format!("{},\n\"x\": [{objects}]\n}}", MODEL[..end].trim_end()).into_bytes();
    let (info, refused) = parse(&bytes);
    let Err(CxfError::Validation { 0: diagnostics, .. }) = refused else {
        panic!("refused");
    };
    let (closing, listed) = diagnostics.split_last().expect("a list");
    let message = "an object in the value of the document's key `x` writes the key `a` 2 times; \
                   an object may write a key once, and a repeat would silently keep only one of \
                   the values";
    assert!(
        listed
            .iter()
            .all(|d: &Diagnostic| d.code == DiagCode::MalformedDocument
                && d.subject.is_none()
                && d.message == message)
    );
    let text: usize = listed.iter().map(|d| d.message.len()).sum();
    assert!(text <= MAX_DIAGNOSTIC_TEXT_BYTES, "{text}");
    assert_eq!(listed.len(), MAX_DIAGNOSTIC_TEXT_BYTES / message.len());
    assert_eq!(closing.code, DiagCode::ResourceLimitExceeded);
    assert!(
        closing.message.starts_with(&format!(
            "{} more diagnostic(s) are not listed, the first of them `malformed-document`",
            REPEATS - listed.len()
        )),
        "{}",
        closing.message
    );
    // The peak is the document's value held as text and the list, never a record a repeat, which
    // would add some 48 MB [measured: 25,928,840 bytes for a document of 14,005,408].
    assert!(
        info.bytes_max <= 2 * bytes.len() as u64 + 2 * MAX_DIAGNOSTIC_TEXT_BYTES as u64,
        "{info:?}, {} bytes",
        bytes.len()
    );
}
