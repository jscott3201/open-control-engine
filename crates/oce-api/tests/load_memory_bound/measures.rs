//! What a read, a load, a parse and a list of findings cost, and what a program holds.

use allocation_counter::measure;
use oce_api::{Engine, ExecutionMode, OcError};
use oce_cxf::{ResolveOptions, import_cxf, parse_document};
use oce_diag::{DiagCode, Diagnostic, DiagnosticList};

use super::{FINDINGS, HELD_RECORDS_A_CANONICAL_BYTE, HELD_RECORDS_A_NODE, warm_up};

/// A load that succeeds.
pub(super) struct Loaded {
    pub(super) engine: Engine,
    /// Its peak.
    pub(super) peak: u64,
    /// What the engine holds once the `LoadedModel` is dropped, and what that model held.
    pub(super) held: u64,
    pub(super) model: u64,
}

/// Load `document` into an engine that holds no program.
pub(super) fn load(document: &[u8], mode: ExecutionMode) -> Loaded {
    warm_up();
    let mut engine = Engine::with_execution_mode(mode);
    let mut returned = None;
    let load = measure(|| returned = Some(engine.load_cxf(document).expect("the document loads")));
    let dropped = measure(|| drop(returned.take()));
    let model = u64::try_from(-dropped.bytes_current).expect("freed");
    Loaded {
        engine,
        peak: load.bytes_max,
        held: u64::try_from(load.bytes_current).expect("held") - model,
        model,
    }
}

/// What a refused load of `document` peaks at, above what `engine` holds.
pub(super) fn refused_load(engine: &mut Engine, document: &[u8]) -> u64 {
    let mut outcome = None;
    let info = measure(|| outcome = Some(engine.load_cxf(document).map(|_| ())));
    let outcome = outcome.expect("ran");
    assert!(matches!(outcome, Err(OcError::Cxf { .. })), "{outcome:?}");
    info.bytes_max
}

/// What a load of `document` peaks at, and how far that is past the model its read returned. The
/// document reads, and the load refuses its model for the canonical encoding.
pub(super) fn load_past_the_encoding(document: &[u8]) -> [u64; 2] {
    warm_up();
    let mut model = None;
    let read = measure(|| {
        model = Some(import_cxf(document, &ResolveOptions::default()).expect("reads"));
    });
    drop(model);
    let mut outcome = None;
    let load = measure(|| outcome = Some(Engine::new().load_cxf(document).map(|_| ())));
    let error = outcome.expect("ran").expect_err("past the budget");
    let refusal = error.diagnostics().last().expect("a finding");
    assert_eq!(refusal.code, DiagCode::ResourceLimitExceeded);
    let budget = "the model's canonical encoding,";
    assert!(refusal.message.starts_with(budget), "{refusal:?}");
    let returned = u64::try_from(read.bytes_current).expect("held");
    [load.bytes_max, load.bytes_max - returned]
}

/// What the parse of `document` peaks at.
pub(super) fn parse_peak(document: &[u8]) -> u64 {
    warm_up();
    let mut parsed = None;
    let info = measure(|| parsed = Some(parse_document(document).expect("parses")));
    drop(parsed);
    info.bytes_max
}

/// What a list of [`FINDINGS`] peaks at. Each is the shortest message the resolver raises about a
/// node, with the subject that costs most a byte: three characters and one shown as an escape.
pub(super) fn findings_peak() -> u64 {
    let mut list = DiagnosticList::with_displayed_subjects();
    let info = measure(|| {
        (0..FINDINGS).for_each(|_| {
            list.push(
                Diagnostic::error(DiagCode::UnresolvedReference, "boundary node not found")
                    .with_subject(r"a:b\u{0007}"),
            );
        });
    });
    assert!(!list.has_ended(), "the text budget holds them");
    info.bytes_max
}

/// What a program of `document` may hold in records, by its canonical encoding and its nodes.
pub(super) fn records_of(engine: &Engine, document: &[u8]) -> u64 {
    let canonical = engine.canonical_content_bytes().expect("encodes").len();
    let nodes = parse_document(document).expect("parses").graph.len();
    HELD_RECORDS_A_CANONICAL_BYTE * canonical as u64 + HELD_RECORDS_A_NODE * nodes as u64
}
