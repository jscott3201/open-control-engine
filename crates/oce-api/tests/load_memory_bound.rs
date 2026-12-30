//! The most a CXF read and a load may cost, and the documents found to come nearest (issue #1502).
//!
//! A host sizes its memory from the figures below, so they are argued and not measured: each term
//! is a budget times what one unit of it may cost, taken from the size of the records the code
//! keeps for it and from how they grow. The sum is the bound. It is well above every peak seen,
//! for no document can fill all the budgets at one moment. `docs/host-responsibilities.md`
//! publishes the sum, the terms and the documents, and `scripts/docs/test_node_cost_figures.py`
//! holds the page to this file.
//!
//! The growth rules: an array that is pushed to holds up to twice its elements, and its old room
//! too while it grows, three times in all; a hash table holds up to 16/7 of its entries with a byte
//! for each, and half that again while it grows; a B-tree node of 11 entries is at least five full.
//!
//! What fails when the code changes: [`the_terms_follow_from_the_budgets`] when a budget moves;
//! the documents when a record grows, a copy is added or an array grows where it was sized. Each
//! document is held twice: to a ceiling close over what it was measured at, and to the terms that
//! it fills, for its own length.
//!
//! Measured with `allocation-counter`: the bytes requested on this thread, without what the
//! allocator adds. The figures are of a 64-bit target.

#![allow(clippy::print_stdout)] // What a test measured is the example the published row gives.

use allocation_counter::measure;
use oce_api::{Engine, ExecutionMode, OcError};
use oce_cxf::{CxfError, ResolveOptions, import_cxf, parse_document};
use oce_diag::{DiagCode, Diagnostic, DiagnosticList};

use crate::cxf_node_cost::{assert_at_most, warm_up};

mod documents;

// ---- The budgets that the terms multiply, each as the code defines it.

/// Each budget's file, and the line of it that defines the budget.
const BUDGETS: [(&str, &str); 19] = [
    (
        include_str!("../src/admission.rs"),
        "pub const MAX_CXF_BYTES: usize = 8 * 1024 * 1024;",
    ),
    (
        include_str!("../src/content_id/mod.rs"),
        "pub(crate) const MAX_CANONICAL_ENCODING_BYTES: usize = 4 * 1024 * 1024;",
    ),
    (
        include_str!("../../oce-expr/src/fuel.rs"),
        "pub const MAX_EVAL_FUEL: u64 = 1 << 24;",
    ),
    (
        include_str!("../../oce-expr/src/eval_array.rs"),
        "pub(crate) const MAX_ARRAY_ELEMENTS: usize = 1 << 20;",
    ),
    (
        include_str!("../../oce-expr/src/lib.rs"),
        "pub const MAX_EXPR_NODES: usize = 4096;",
    ),
    (
        include_str!("../../oce-cxf/src/document_budget.rs"),
        "pub const MAX_DOCUMENT_NODES: usize = 1 << 16;",
    ),
    (
        include_str!("../../oce-cxf/src/document_budget.rs"),
        "pub const MAX_DOCUMENT_LIST_ELEMENTS: usize = crate::arrays::MAX_DOCUMENT_ARRAY_ELEMENTS;",
    ),
    (
        include_str!("../../oce-cxf/src/document_budget.rs"),
        "pub const MAX_DOCUMENT_JSON_VALUES: usize = 1 << 16;",
    ),
    (
        include_str!("../../oce-cxf/src/arrays.rs"),
        "pub(crate) const MAX_DOCUMENT_ARRAY_ELEMENTS: usize = 1 << 20;",
    ),
    (
        include_str!("../../oce-cxf/src/arrays.rs"),
        "pub(crate) const MAX_DOCUMENT_ARRAY_PATH_BYTES: usize = 64 * MAX_DOCUMENT_ARRAY_ELEMENTS;",
    ),
    (
        include_str!("../../oce-cxf/src/arrays.rs"),
        "pub(crate) const MAX_DOCUMENT_MINTED_ARRAY_ELEMENTS: usize = 1 << 16;",
    ),
    (
        include_str!("../../oce-cxf/src/expansion_budget.rs"),
        "pub(super) const MAX_CONTEXT_EXPANSION_BYTES: usize = 8 * 1024 * 1024;",
    ),
    (
        include_str!("../../oce-cxf/src/instance_path_budget.rs"),
        "pub(crate) const MAX_DOCUMENT_INSTANCE_PATH_BYTES: usize = 8 * 1024 * 1024;",
    ),
    (
        include_str!("../../oce-cxf/src/parameter_reads.rs"),
        "pub(crate) const MAX_DOCUMENT_STRING_PARAMETER_BYTES: usize = 8 * 1024 * 1024;",
    ),
    (
        include_str!("../../oce-cxf/src/resolve/composite.rs"),
        "const MAX_COMPOSITE_BOUNDARY_TARGETS: usize = 65_536;",
    ),
    (
        include_str!("../../oce-diag/src/diagnostic_list.rs"),
        "pub const MAX_DIAGNOSTIC_TEXT_BYTES: usize = 8 * 1024 * 1024;",
    ),
    (
        include_str!("../../oce-validate/src/rules/label_budget.rs"),
        "pub(crate) const MAX_DOCUMENT_LABEL_BYTES: usize = 8 * 1024 * 1024;",
    ),
    (
        include_str!("../../oce-blocks/src/constructed.rs"),
        "pub const MAX_CONSTRUCTED_WORDS: usize = 1 << 22;",
    ),
    (
        include_str!("../../oce-graph/src/lib.rs"),
        "pub const MAX_STATE_WORDS: usize = 1 << 22;",
    ),
];

/// The most budgets of text there are: the document's own bytes, the prefixes its `@context` adds,
/// the instance paths, the strings of parameters, the labels and the diagnostics are 8 MiB each.
const TEXT_BUDGET: u64 = 8_388_608;
const NODE_BUDGET: u64 = 65_536;
const CANONICAL_BUDGET: u64 = 4_194_304;
const WORD_BUDGET: u64 = 4_194_304;
const _: () = assert!(TEXT_BUDGET == oce_api::MAX_CXF_BYTES as u64);
const _: () = assert!(TEXT_BUDGET == oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES as u64);
const _: () = assert!(NODE_BUDGET == oce_cxf::MAX_DOCUMENT_NODES as u64);
const _: () = assert!(NODE_BUDGET == oce_cxf::MAX_DOCUMENT_JSON_VALUES as u64);
const _: () = assert!(WORD_BUDGET == oce_blocks::MAX_CONSTRUCTED_WORDS as u64);
const _: () = assert!(WORD_BUDGET == oce_graph::MAX_STATE_WORDS as u64);

// ---- What a read may cost.

/// The records that the terms count, on a 64-bit target. A pointer's size tells the target.
const _: () = assert!(
    size_of::<usize>() != 8
        || (size_of::<oce_model::Value>() == 24
            && size_of::<oce_model::BlockInstance>() == 112
            && size_of::<oce_model::Connector>() == 144
            && size_of::<Diagnostic>() == 56
            && size_of::<oce_api::DiagnosticRecord>() == 104)
);

/// The arrays of the one expression being evaluated, 24 bytes a value. The arrays an evaluation
/// builds are charged to its fuel, 2^24 elements. A comprehension also takes room for its results
/// at once, as many as its source has and charged to nothing until they exist
/// (`oce-expr/src/eval_comprehension.rs`), so that room is at most as much again. One array is
/// allocated before it is charged and one is copied while it is promoted, 2^20 elements each; and
/// each of the 4,096 nodes of an expression may hold a value. The parse that comes before costs
/// less, 603,979,776 bytes at 8 MiB of tokens, and has ended by then. The arrays of an attribute
/// are built while the resolver holds its records, so this term adds to the next.
const EXPRESSION: u64 = 855_736_320;
const _: () = assert!(EXPRESSION == (2 * (1 << 24) + 2 * (1 << 20) + 4_096) * 24);

/// What the reader may keep for a byte of the document. The costliest record a byte is an edge
/// from a root input to a root output, `{"@id":"a:b"},` and so at least 14 bytes, once
/// `resolve/pass_through.rs` has made it a block and two connectors: 35 for the reference, 16 for
/// its lowered target, 39 and 39 for the two sets that find a repeated pair, 64 for the pair, 224
/// for the block in an array of twice its length, 56 for its class, 8 for its two port lists, 576
/// for two connectors in an array of twice their length, 8 for the external input, and 288 more
/// while the connectors' array grows: 1,353.
const BYTES_A_DOCUMENT_BYTE: u64 = 97;
const BYTES_A_PAIR: u64 = 1_353;
const _: () = assert!(BYTES_A_DOCUMENT_BYTE == BYTES_A_PAIR.div_ceil(14));
const DOCUMENT: u64 = 813_694_976;
const _: () = assert!(DOCUMENT == BYTES_A_DOCUMENT_BYTE * TEXT_BUDGET);

/// The names of array elements, which repeat their parameter's: 64 MiB of text for the elements a
/// document writes, whose records its bytes pay for; and 127 bytes for each of the 65,536 elements
/// that a broadcast, an array expression or a repeated listing makes without writing them.
const ELEMENT_NAMES: u64 = 75_431_936;
const _: () = assert!(ELEMENT_NAMES == 64 * (1 << 20) + NODE_BUDGET * 127);

/// The pairs that a nested boundary makes of the inputs that drive it and the outputs it drives,
/// which no edge of the document writes: at most 65,536 are examined.
const BOUNDARY_FAN_OUT: u64 = 88_670_208;
const _: () = assert!(BOUNDARY_FAN_OUT == 65_536 * BYTES_A_PAIR);

/// The text a read holds and the document does not write. An identifier under a prefix of the
/// `@context` is held up to five times at once (in the node or reference, for the edge it is
/// compared by, for the lowered target, for the signal and as a finding's subject), an instance
/// path three times (the derived port's, the interface's and the connector's), and a string
/// parameter once.
const EXPANDED_IDENTIFIERS: u64 = 41_943_040;
const INSTANCE_PATHS: u64 = 25_165_824;
const STRING_PARAMETERS: u64 = 8_388_608;
const _: () = assert!(EXPANDED_IDENTIFIERS == 5 * TEXT_BUDGET);
const _: () = assert!(INSTANCE_PATHS == 3 * TEXT_BUDGET);
const _: () = assert!(STRING_PARAMETERS == TEXT_BUDGET);

/// The findings: 8 MiB of text, and 348 bytes a finding beside it. The costliest is the shortest
/// with a subject that is shown escaped, at least 34 bytes of text: 168 for its record in an array
/// that grows, 46 for the headers of the subject's two spellings, and 76 and 58 for its entries in
/// the reader's two tables of shown subjects. One without an escape costs less a byte.
const DIAGNOSTICS: u64 = 94_248_212;
const _: () = assert!(DIAGNOSTICS == TEXT_BUDGET + TEXT_BUDGET / 34 * 348);

/// The most the read of a document of at most 8 MiB may cost, and a load of it into an engine that
/// holds no program. The facade refuses a longer document; `import_cxf` has no limit of its own.
const READ_BOUND: u64 = 2_003_279_124;
const _: () = assert!(
    READ_BOUND
        == EXPRESSION
            + DOCUMENT
            + ELEMENT_NAMES
            + BOUNDARY_FAN_OUT
            + EXPANDED_IDENTIFIERS
            + INSTANCE_PATHS
            + STRING_PARAMETERS
            + DIAGNOSTICS
);

/// What the load holds at most after its read: the model it was given and all the facade makes of
/// it, in either execution mode. No expression is evaluated any more, so it is less than the read
/// may cost, and the bound of a read is the bound of a load. The model's canonical encoding is at
/// most 4 MiB: 196 bytes for each byte of it and 4,130 for each node pay for the records of
/// blocks, connectors and parameters, of which a `CalendarTime` has the most, one block and six
/// connectors in 92 bytes and one node. Beside them: eight copies of the names, four of the
/// labels, two of the string parameters, 240 bytes for a declared attribute, the constructed words
/// twice and the state words twice. And the warnings of the reader, the unification and the
/// validation, 8 MiB of text each, in the model's list, the report's copy and the receipt's:
/// 663 bytes a warning beside the text, for one of at least 34 bytes of the reader and of at
/// least 64 of the two others.
const WORK_AFTER_THE_READ: u64 = 1_907_228_165;
const _: () = assert!(
    WORK_AFTER_THE_READ
        == 196 * CANONICAL_BUDGET
            + 4_130 * NODE_BUDGET
            + (8 * 3 + 4 + 2) * TEXT_BUDGET
            + 240 * NODE_BUDGET
            + 2 * WORD_BUDGET * 8
            + 2 * WORD_BUDGET * 8
            + 3 * 3 * TEXT_BUDGET
            + 663 * (TEXT_BUDGET / 34 + 2 * (TEXT_BUDGET / 64))
);
const _: () = assert!(WORK_AFTER_THE_READ < READ_BOUND);

// ---- What a loaded program holds, which a load over it adds to.

/// The records of the model and of the engine's tables: 64 bytes for each byte of the canonical
/// encoding and 1,280 for each node.
const HELD_RECORDS_A_CANONICAL_BYTE: u64 = 64;
const HELD_RECORDS_A_NODE: u64 = 1_280;
const HELD_RECORDS: u64 = 352_321_536;
const _: () = assert!(
    HELD_RECORDS
        == HELD_RECORDS_A_CANONICAL_BYTE * CANONICAL_BUDGET + HELD_RECORDS_A_NODE * NODE_BUDGET
);

/// The names three times, of the document, of its prefixes and of its instance paths; the labels
/// twice; the string parameters.
const HELD_TEXT: u64 = 100_663_296;
const _: () = assert!(HELD_TEXT == (3 * 3 + 2 + 1) * TEXT_BUDGET);

/// The attributes as the document declared them: 240 bytes each, at most one a plain-JSON value.
const HELD_DECLARATIONS: u64 = 15_728_640;
const _: () = assert!(HELD_DECLARATIONS == 240 * NODE_BUDGET);

/// The words that blocks construct from their parameters, and the state words: in Checked
/// execution twice, in Reference once.
const HELD_CONSTRUCTED: u64 = 33_554_432;
const HELD_STATE: u64 = 67_108_864;
const HELD_STATE_REFERENCE: u64 = 33_554_432;
const _: () = assert!(HELD_CONSTRUCTED == WORD_BUDGET * 8);
const _: () = assert!(HELD_STATE == 2 * WORD_BUDGET * 8);
const _: () = assert!(HELD_STATE_REFERENCE == WORD_BUDGET * 8);

/// The most an engine holds once a load has returned, without the `LoadedModel` it returned.
const HELD_BOUND: u64 = 569_376_768;
const HELD_BOUND_REFERENCE: u64 = 535_822_336;
const _: () = assert!(
    HELD_BOUND == HELD_RECORDS + HELD_TEXT + HELD_DECLARATIONS + HELD_CONSTRUCTED + HELD_STATE
);
const _: () = assert!(HELD_BOUND_REFERENCE == HELD_BOUND - HELD_STATE + HELD_STATE_REFERENCE);

/// The most a load over a program costs in all, with the program and without a snapshot that the
/// host holds through it.
const OVER_A_PROGRAM_BOUND: u64 = 2_572_655_892;
const OVER_A_PROGRAM_BOUND_REFERENCE: u64 = 2_539_101_460;
const _: () = assert!(OVER_A_PROGRAM_BOUND == READ_BOUND + HELD_BOUND);
const _: () = assert!(OVER_A_PROGRAM_BOUND_REFERENCE == READ_BOUND + HELD_BOUND_REFERENCE);

// ---- The documents of the search, and what each may cost.

/// The arrays nested in the one expression of [`documents::nested_subscripts`] and
/// [`documents::nested_comprehensions`].
const EXPRESSION_DEPTH: usize = 16;
const SMALL_DOCUMENT: u64 = 1_024;
const SUBSCRIPTS_CEILING: u64 = 404_000_000;
const COMPREHENSIONS_CEILING: u64 = 834_000_000;

/// The references of [`documents::references_beside_a_nested_port`].
const REFERENCES: usize = 535_000;
const REFERENCES_CEILING: u64 = 516_000_000;

/// The root inputs and the root outputs of [`documents::crossed_roots`], connected each to each.
const CROSSED: [usize; 2] = [245, 2_400];
const CROSSED_CEILING: u64 = 645_000_000;

/// The elements of the array of [`documents::long_element_names`], and the characters of its
/// parameter's name, which each element's name repeats.
const NAMED_ELEMENTS: [usize; 2] = [140_000, 455];
const NAMED_ELEMENTS_CEILING: u64 = 75_000_000;

/// The root inputs that drive the nested input of [`documents::fanned_boundary`], and the root
/// outputs it drives.
const FAN: usize = 254;
const FAN_CEILING: u64 = 46_000_000;

/// The references of [`documents::long_prefix`], and the characters their prefix stands for.
const EXPANDED: [usize; 2] = [120, 65_500];
const EXPANDED_CEILING: u64 = 24_000_000;

/// The blocks of [`documents::long_named_blocks`], and the characters of the prefix of each.
const LONG_NAMES: [usize; 2] = [34, 40_000];
const LONG_NAMES_CEILING: u64 = 44_000_000;
const LONG_NAMES_LOAD_CEILING: u64 = 52_500_000;
const LONG_NAMES_HELD_CEILING: u64 = 26_300_000;

/// The lists and the elements of [`documents::repeated_lists_beside_boxed_terms`], and the
/// characters added to each parameter's name: the costliest of the counts and names tried.
const LISTS: [usize; 2] = [1_024, 1_021];
const LISTS_NAME: usize = 50;
const LISTS_CEILING: u64 = 240_500_000;
const NAMED_LISTS_CEILING: u64 = 291_000_000;

/// The diagnostics of [`findings_peak`], as many of 34 bytes as the text budget holds.
const FINDINGS: usize = 246_723;
const _: () = assert!(FINDINGS as u64 == TEXT_BUDGET / 34);
const FINDINGS_CEILING: u64 = 29_500_000;

/// The room that lists nested in each other may take while they are read: two and a half times
/// 2^20 slots of 32 bytes, for each open list keeps the room it grew to.
const LIST_SLOTS: u64 = 83_886_080;
const _: () = assert!(LIST_SLOTS == 5 * oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS as u64 / 2 * 32);

/// The root inputs and the root outputs crossed in [`documents::everything`], the heaviest read
/// found: what can be at its worst at one line of the reader, in one document.
const EVERYTHING_CROSSED: [usize; 2] = [231, 2_400];
const EVERYTHING_CEILING: u64 = 1_504_000_000;

/// The `CalendarTime` blocks of [`documents::calendars`]: with them the model is just under the
/// canonical encoding's budget.
const CALENDARS: usize = 44_500;
/// The window of its `TriggeredMovingMean`, which fills the state budget.
const WINDOW: usize = 4_194_300;
/// Its blocks that one output drives, and the bytes of that output's `quantity`, which each of
/// their inputs then holds: together the label budget.
const DRIVEN: [usize; 2] = [195, 42_000];
/// The outputs of its `RealScalarReplicator`, which use up the nodes and no canonical byte, and the
/// characters of the prefix they are named under, which uses up the bytes a `@context` may add.
const REPLICATED: [usize; 2] = [20_434, 130];
/// The heaviest load found that succeeds, what the engine then holds, and what the `LoadedModel`
/// adds for a host that keeps it.
const CALENDARS_CEILING: u64 = 678_000_000;
const CALENDARS_REFERENCE_CEILING: u64 = 631_000_000;
const CALENDARS_HELD_CEILING: u64 = 381_000_000;
const CALENDARS_HELD_REFERENCE_CEILING: u64 = 334_000_000;
const LOADED_MODEL_CEILING: u64 = 207_500_000;
/// The heaviest read over that program, in all.
const OVER_A_PROGRAM_CEILING: u64 = 1_885_000_000;

const _: () = assert!(EVERYTHING_CEILING < READ_BOUND);
const _: () = assert!(CALENDARS_CEILING < WORK_AFTER_THE_READ);
const _: () = assert!(CALENDARS_HELD_CEILING < HELD_BOUND);
const _: () = assert!(CALENDARS_HELD_REFERENCE_CEILING < HELD_BOUND_REFERENCE);
const _: () = assert!(OVER_A_PROGRAM_CEILING < OVER_A_PROGRAM_BOUND);

/// Print `measured`, and fail when it is past what `document` may cost by the bound: 97 bytes for
/// each of its bytes, and the `terms` whose budgets it fills.
fn assert_within_terms(what: &str, measured: u64, document: &[u8], terms: &[u64]) {
    let share = BYTES_A_DOCUMENT_BYTE * document.len() as u64 + terms.iter().sum::<u64>();
    println!("measured: {what}: {measured} of {share}, its terms");
    assert!(
        measured <= share,
        "{what}: {measured}, past its terms, {share}"
    );
}

/// Read `document`, which is refused for `refused` among others or else reads, and hold the peak
/// to `ceiling` and to its `terms`.
fn assert_read(
    what: &str,
    document: &[u8],
    refused: Option<DiagCode>,
    ceiling: u64,
    terms: &[u64],
) {
    warm_up();
    let mut outcome = None;
    let info = measure(|| {
        outcome = Some(import_cxf(document, &ResolveOptions::default()).map(|_| ()));
    });
    match (outcome.expect("ran"), refused) {
        (Ok(()), None) => {}
        (Err(CxfError::Validation { diagnostics, .. }), Some(code)) => {
            assert!(diagnostics.iter().any(|found| found.code == code), "{code}");
        }
        (outcome, _) => panic!("{what}: {outcome:?}"),
    }
    assert_at_most(what, info.bytes_max, ceiling);
    assert_within_terms(what, info.bytes_max, document, terms);
}

/// Load [`documents::calendars`] in `mode`, and hold the load, the program and the model it
/// returns to their ceilings, and the program to its terms with `state` words.
fn assert_calendars(
    mode: ExecutionMode,
    [load_ceiling, held_ceiling]: [u64; 2],
    state: u64,
) -> Loaded {
    let document = documents::calendars();
    let loaded = load(&document, mode);
    assert_at_most("calendars, loaded", loaded.peak, load_ceiling);
    assert_at_most("calendars, held", loaded.held, held_ceiling);
    assert_at_most("calendars, returned", loaded.model, LOADED_MODEL_CEILING);
    let records = records_of(&loaded.engine, &document);
    assert_within_terms(
        "calendars, held",
        loaded.held,
        &[],
        &[
            records,
            HELD_TEXT,
            HELD_DECLARATIONS,
            HELD_CONSTRUCTED,
            state,
        ],
    );
    loaded
}

/// A load that succeeds.
struct Loaded {
    engine: Engine,
    /// Its peak.
    peak: u64,
    /// What the engine holds once the `LoadedModel` is dropped, and what that model held.
    held: u64,
    model: u64,
}

/// Load `document` into an engine that holds no program.
fn load(document: &[u8], mode: ExecutionMode) -> Loaded {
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
fn refused_load(engine: &mut Engine, document: &[u8]) -> u64 {
    let mut outcome = None;
    let info = measure(|| outcome = Some(engine.load_cxf(document).map(|_| ())));
    let outcome = outcome.expect("ran");
    assert!(matches!(outcome, Err(OcError::Cxf { .. })), "{outcome:?}");
    info.bytes_max
}

/// What the parse of `document` peaks at.
fn parse_peak(document: &[u8]) -> u64 {
    warm_up();
    let mut parsed = None;
    let info = measure(|| parsed = Some(parse_document(document).expect("parses")));
    drop(parsed);
    info.bytes_max
}

/// What a list of [`FINDINGS`] peaks at. Each is the shortest message the resolver raises about a
/// node, with the subject that costs most a byte: three characters and one shown as an escape.
fn findings_peak() -> u64 {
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
fn records_of(engine: &Engine, document: &[u8]) -> u64 {
    let canonical = engine.canonical_content_bytes().expect("encodes").len();
    let nodes = parse_document(document).expect("parses").graph.len();
    HELD_RECORDS_A_CANONICAL_BYTE * canonical as u64 + HELD_RECORDS_A_NODE * nodes as u64
}

#[test]
fn the_terms_follow_from_the_budgets() {
    // The terms are checked against their formulas where they are written. Here each budget is
    // held to the line that defines it: a budget that moves moves its term, and the page.
    let moved: Vec<&str> = BUDGETS
        .iter()
        .filter(|(file, line)| file.lines().filter(|found| found == line).count() != 1)
        .map(|(_, line)| *line)
        .collect();
    assert_eq!(moved, Vec::<&str>::new());
}

#[test]
fn the_arrays_of_one_expression_stay_within_their_term() {
    assert_at_most(
        "nested subscripts, their document",
        documents::nested_subscripts().len() as u64,
        SMALL_DOCUMENT,
    );
    assert_read(
        "nested subscripts",
        &documents::nested_subscripts(),
        None,
        SUBSCRIPTS_CEILING,
        &[EXPRESSION],
    );
    assert_at_most(
        "nested comprehensions, their document",
        documents::nested_comprehensions().len() as u64,
        SMALL_DOCUMENT,
    );
    assert_read(
        "nested comprehensions",
        &documents::nested_comprehensions(),
        Some(DiagCode::GroundingFailed),
        COMPREHENSIONS_CEILING,
        &[EXPRESSION],
    );
}

#[test]
fn references_beside_a_nested_port_stay_within_their_term() {
    assert_read(
        "references beside a nested port",
        &documents::references_beside_a_nested_port(),
        Some(DiagCode::UnresolvedReference),
        REFERENCES_CEILING,
        &[],
    );
}

#[test]
fn edges_from_root_inputs_to_root_outputs_stay_within_their_term() {
    assert_read(
        "crossed roots",
        &documents::crossed_roots(),
        Some(DiagCode::SingleAssignment),
        CROSSED_CEILING,
        &[],
    );
}

#[test]
fn text_that_the_document_does_not_write_stays_within_its_terms() {
    assert_read(
        "long element names",
        &documents::long_element_names(),
        Some(DiagCode::SingleAssignment),
        NAMED_ELEMENTS_CEILING,
        &[ELEMENT_NAMES],
    );
    assert_read(
        "a long prefix",
        &documents::long_prefix(),
        Some(DiagCode::SingleAssignment),
        EXPANDED_CEILING,
        &[EXPANDED_IDENTIFIERS],
    );
    assert_read(
        "a boundary fanned out",
        &documents::fanned_boundary(),
        Some(DiagCode::SingleAssignment),
        FAN_CEILING,
        &[BOUNDARY_FAN_OUT],
    );
}

#[test]
fn long_names_stay_within_their_terms_read_and_loaded() {
    let document = documents::long_named_blocks();
    assert_read(
        "long block names",
        &document,
        None,
        LONG_NAMES_CEILING,
        &[EXPANDED_IDENTIFIERS, INSTANCE_PATHS],
    );
    // The program holds three copies of the instance paths and of what the prefix adds.
    let loaded = load(&document, ExecutionMode::Checked);
    assert_at_most(
        "long block names, loaded",
        loaded.peak,
        LONG_NAMES_LOAD_CEILING,
    );
    assert_at_most(
        "long block names, held",
        loaded.held,
        LONG_NAMES_HELD_CEILING,
    );
    assert_within_terms(
        "long block names, held",
        loaded.held,
        &document,
        &[records_of(&loaded.engine, &document), 2 * INSTANCE_PATHS],
    );
}

#[test]
fn findings_stay_within_their_term() {
    // The reader's own tables of shown subjects come on top of the list; the term has 134 bytes a
    // finding for them.
    assert_at_most("findings", findings_peak(), FINDINGS_CEILING);
    assert_within_terms(
        "findings",
        findings_peak(),
        &[],
        &[DIAGNOSTICS - TEXT_BUDGET / 34 * 134],
    );
}

#[test]
fn lists_that_are_listed_twice_stay_within_their_terms() {
    assert_read(
        "lists listed twice",
        &documents::repeated_lists_beside_boxed_terms(0),
        Some(DiagCode::ResourceLimitExceeded),
        LISTS_CEILING,
        &[],
    );
}

#[test]
fn lists_with_long_element_names_stay_within_their_terms() {
    assert_read(
        "lists with long names",
        &documents::repeated_lists_beside_boxed_terms(LISTS_NAME),
        Some(DiagCode::ResourceLimitExceeded),
        NAMED_LISTS_CEILING,
        &[ELEMENT_NAMES],
    );
}

#[test]
fn nested_lists_take_the_room_of_their_slots() {
    assert_at_most(
        "nested lists, parsed",
        parse_peak(&documents::nested_lists()),
        LIST_SLOTS,
    );
}

#[test]
fn the_terms_that_meet_at_one_line_stay_within_the_bound() {
    assert_read(
        "every term at once",
        &documents::everything(),
        Some(DiagCode::SingleAssignment),
        EVERYTHING_CEILING,
        &[
            EXPRESSION,
            ELEMENT_NAMES,
            BOUNDARY_FAN_OUT,
            EXPANDED_IDENTIFIERS,
            DIAGNOSTICS,
        ],
    );
}

#[test]
fn a_program_and_the_load_over_it_stay_within_their_bounds() {
    let mut loaded = assert_calendars(
        ExecutionMode::Checked,
        [CALENDARS_CEILING, CALENDARS_HELD_CEILING],
        HELD_STATE,
    );
    // A document that is refused costs its read, and the engine keeps its program through it.
    assert_at_most(
        "every term at once over calendars, in all",
        loaded.held + refused_load(&mut loaded.engine, &documents::everything()),
        OVER_A_PROGRAM_CEILING,
    );
}

#[test]
fn a_program_in_reference_execution_stays_within_its_bound() {
    assert_calendars(
        ExecutionMode::Reference,
        [
            CALENDARS_REFERENCE_CEILING,
            CALENDARS_HELD_REFERENCE_CEILING,
        ],
        HELD_STATE_REFERENCE,
    );
}
