#![forbid(unsafe_code)]
//! `oce-cxf` — CXF (Control eXchange Format, a JSON-LD representation of CDL) import/export for
//! the Open Control Engine.
//!
//! CXF is the v1 ingest format (FRAME D2): it arrives already flattened/monomorphic and maps
//! ~1:1 to the `oce-model` graph. The importer uses lossless "Layer A" serde DTOs (untagged
//! value sums, flatten-passthrough) plus a resolver that lowers `@graph` **directly** to the flat
//! `oce_model::ModelGraph` (AD-1), joining instances to their block class by class IRI. This crate
//! is **Group A** (no store, no database); it depends on `serde`/`serde_json`/`oce-diag` plus
//! `oce-blocks` (the registry, for class resolution) and `oce-expr` (Ground-mode bindings).
//!
//! The lossless Layer-A DTO ([`dto`]), [`parse_document`], the resolver ([`import_cxf`]),
//! and the minimal RT-2 exporter ([`export()`]) are implemented. The exporter covers the flat,
//! ground, single-root, scalar-parameter subset — exactly what the resolver produces for that
//! shape of document — plus the in-subset §7.4.1 connector attributes. Losing an imported
//! endpoint returns [`oce_diag::DiagCode::IoIdentityLoss`] without bytes or a report.
//! Only flat graphs without source provenance can omit enum-bearing blocks and downstream
//! consumers with warnings and export the remainder. See [`export()`] for the full contract.

use oce_model::ModelGraph;

// The in-crate tests that count what an import costs read integration-test support files in place,
// which name this crate `oce_cxf`.
#[cfg(test)]
extern crate self as oce_cxf;

mod array_lists;
mod arrays;
mod authored_diagnostics;
mod authored_nodes;
mod bridge;
mod document_budget;
mod document_groundings;
pub mod dto;
mod dto_read;
mod dto_read_objects;
mod engineering;
#[cfg(test)]
mod error_texts_tests;
mod excerpt;
mod expand;
mod export;
mod export_attrs;
mod export_defer;
mod export_pass_through;
#[cfg(test)]
mod export_tests;
mod format_controls;
#[cfg(test)]
mod g36_catalog_fixture_manifest;
#[cfg(test)]
mod g36_catalog_guard_data;
#[cfg(test)]
mod g36_catalog_guard_helpers;
#[cfg(test)]
mod g36_catalog_guard_support;
#[cfg(test)]
mod g36_catalog_literal_guard;
#[cfg(test)]
mod g36_catalog_package_guard;
#[cfg(test)]
mod g36_catalog_tests;
mod ground;
mod instance_path_budget;
mod integer_tokens;
mod json_members;
mod json_text;
mod json_text_read;
mod key;
mod namespace_near_miss;
mod node_map;
mod parameter_reads;
mod repeated_members;
mod resolve;
mod scope_chain;
#[cfg(test)]
mod scope_chain_tests;
mod semantic;
mod sibling_bindings;
#[cfg(test)]
mod tests;
mod translation_software;
mod unit_iri;
mod work;

pub use document_budget::{
    MAX_DOCUMENT_JSON_VALUES, MAX_DOCUMENT_LIST_ELEMENTS, MAX_DOCUMENT_NODES,
};
pub use dto::{Context, CxfDocument, CxfValue, IriRef, Node, OneOrMany, TermAttr, TypedLiteral};
pub use json_members::JsonMembers;
pub use json_text::JsonText;
pub use oce_diag::{is_cxf_invisible, is_format_or_control};
pub use resolve::{ImportMode, ResolveOptions, ValidationReport};
pub use unit_iri::{QUDT_SCHEMA_NAMESPACES, QUDT_UNIT_NAMESPACES, QUDT_UNITS, unit_of_iri};

/// A CXF import/export error. Ingest failures in bounded parser and composite-lowering paths are
/// typed. Composite boundary lowering rejects paths beyond 64 non-top hops or documents beyond
/// 65,536 target examinations or 8 MiB of aggregate target-IRI bytes within boundary walks.
/// Variants follow doc 04 §5; kept `#[non_exhaustive]` so resolver/exporter error variants can be
/// added without breaking callers.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CxfError {
    /// The input was not valid JSON / JSON-LD.
    #[error("CXF JSON parse error: {source}")]
    #[non_exhaustive]
    Json {
        /// What the JSON reader refused, with its line and column.
        #[from]
        source: serde_json::Error,
    },
    /// Validation produced one or more diagnostics, at least one of them an error (the shared
    /// [`oce_diag`] vocabulary, so a host sees one diagnostic shape across resolve + validate).
    ///
    /// The document reader displays authored fields in messages and subjects as visible excerpts:
    /// at most 512 source bytes for subjects and identifiers, or 64 for literal and other free
    /// text. Each is cut on a UTF-8 boundary and followed by `…` only if truncated, then format
    /// and control characters are escaped. Different subjects can display alike.
    ///
    /// An import's list holds at most 8 MiB (8,388,608 bytes) of message and subject text, a
    /// subject counted for every diagnostic that carries it (GitHub issue #695). The first
    /// diagnostic that does not fit ends the list, and its last entry is then one
    /// [`oce_diag::DiagCode::ResourceLimitExceeded`] error, with no subject, whose message
    /// starts with how many diagnostics were raised and are not listed and names the first of
    /// them. An export's list is held to the same bound, its deferral warnings included
    /// (issue #753).
    #[error("CXF validation failed with {} diagnostic(s)", .diagnostics.len())]
    #[non_exhaustive]
    Validation {
        /// The findings, warnings among them.
        diagnostics: Vec<oce_diag::Diagnostic>,
    },
}

/// Deserialize a CXF JSON-LD document into the lossless [`CxfDocument`] Layer-A DTO (doc 04 §6).
///
/// This is the low-level entry point for round-trip / inspection / editing. `parse_document`
/// then serialize reproduces the input losslessly, modulo JSON key ordering / whitespace (RT-1).
/// It assigns **no** semantics — interpretation happens in the resolver.
///
/// It builds each value once, with no buffered copy, and holds each list with no spare room
/// (issue #847), but it applies no budget: every `@graph` element becomes a [`Node`] of 496 bytes,
/// every list element a slot of 32 and every key no field models a member of 32 and its value's
/// text, so a caller parsing untrusted bytes bounds them first, as [`import_cxf`] does
/// ([`MAX_DOCUMENT_NODES`], [`MAX_DOCUMENT_LIST_ELEMENTS`], [`MAX_DOCUMENT_JSON_VALUES`]).
///
/// A document that writes a member twice in one object, at any depth, is refused: a node's key,
/// a key of any object in a value, a reference's or a typed literal's other key, a term of the
/// `@context` map or of one map of a `@context` list, or a key of the document itself (issues
/// #898 and #899). JSON leaves such an object to each reader, and keeping either value would
/// pick one of two the author wrote. Keys are compared after JSON unescaping, byte for byte, with
/// no Unicode normalization. A term bound in two maps of a `@context` list is not a repeat, and
/// this parse, which assigns no meaning, reads it; [`import_cxf`] refuses one bound to two
/// different IRIs that way (issue #902).
///
/// # Errors
/// - [`CxfError::Json`] if `bytes` is not valid JSON in the CXF document shape. A modeled key
///   written twice on a node, a reference's `@id`, and `@context` or `@graph` written twice are
///   refused this way (`duplicate field`), as is a typed literal that writes `@value` or `@type`
///   twice; such an error is returned before any repeat below.
/// - [`CxfError::Validation`] for a bare integer outside `i64` in an `S231:value`,
///   `min`, `max` or `nominal` field (including list elements). `-0` reads as Integer zero.
///   The shape and repeated-member checks run first. This includes aliases and full IRIs.
/// - [`CxfError::Validation`] if the document is otherwise read but writes a member twice: one
///   [`oce_diag::DiagCode::MalformedDocument`] error for each key of each object that writes it
///   more than once, naming the key (512 bytes for a `scheme://` IRI or context term, 64 otherwise,
///   before escaping invisible characters, a node's own key included: issue #901), how many times
///   it is written and where, sorted as every refusal list is, within the budget of
///   [`CxfError::Validation`]. Its subject is the node
///   for a repeat on a node or in one of its values (a visible excerpt of its `@id`, or
///   `@graph[i]` when it wrote none);
///   the term for a term bound twice in a map of the `@context` and for a repeat inside a term's
///   definition in the `@context` map; and none for a repeat inside an entry of a `@context` list
///   or at the document's top level. Authored subjects are display text: at most 512 source bytes
///   on a UTF-8 boundary, with `…` on truncation and invisible characters escaped. Different
///   identities can have the same excerpt. A parse that cannot read back what it recorded is refused the
///   same way, with one `MalformedDocument` error that says so, never returned as a document with
///   no repeat (issue #901; nothing in this crate can cause it).
pub fn parse_document(bytes: &[u8]) -> Result<CxfDocument, CxfError> {
    semantic::preflight(bytes)?;
    let mut doc = read_document(bytes)?;
    expand::check_literal_tokens(&mut doc, bytes).map_err(|error| CxfError::Validation {
        diagnostics: vec![error],
    })?;
    Ok(doc)
}

/// Import checks the original integer tokens after the property-key rewrite, so aliases
/// and compact keys are checked together, before any grounding.
fn read_document(bytes: &[u8]) -> Result<CxfDocument, CxfError> {
    let (parsed, repeats) =
        repeated_members::recording(|| serde_json::from_slice::<CxfDocument>(bytes));
    let document = parsed?;
    if repeats.is_empty() {
        Ok(document)
    } else {
        Err(CxfError::Validation {
            diagnostics: resolve::sorted_refusals(repeats),
        })
    }
}

/// Serialize a [`CxfDocument`] Layer-A DTO back to JSON-LD bytes (the RT-1 round-trip partner of
/// [`parse_document`]).
///
/// For an annotated DTO both the compact source spelling (before normalizing
/// the record arrays) and the canonical output must independently fit 8 MiB.
/// The source must pass [`import_cxf`] with default options.
///
/// # Errors
/// Returns [`CxfError::Json`] if serialization fails or [`CxfError::Validation`]
/// for invalid project property placement, records, model or output budget.
pub fn write_document(doc: &CxfDocument) -> Result<Vec<u8>, CxfError> {
    semantic::write(doc)
}

/// Inclusive deterministic work budget shared by all expression parses and evaluations in
/// one [`import_cxf`] call (issues #365 and #798).
///
/// Each actual parse first costs one unit per UTF-8 source byte, including failed parses,
/// dependency discovery, guards (before normalization), symbolic dimensions, attribute
/// bounds and parameter values. A cache hit pays no source charge. Each owner still pays
/// the evaluation work of a shared result. A refused charge spends nothing and reports
/// [`oce_expr::ExprError::ExpressionTooExpensive`] through the site's diagnostic.
/// [`oce_expr::MAX_EVAL_FUEL`] separately caps each evaluation at 2^24 units.
pub const MAX_DOCUMENT_EVAL_FUEL: u64 = 1 << 26;

/// Import a CXF JSON-LD document into the flat [`ModelGraph`] (D1's executable truth), lowering the
/// lossless Layer-A DTO directly via the resolver. Ground mode evaluates every parameter
/// binding to a ground literal.
///
/// Returns `Ok((graph, report))` where `report` carries the top-composite model `@id` plus
/// `Warning`/`Info` diagnostics only (zero errors). On any [`oce_diag::Severity::Error`]
/// diagnostic — or any `Warning` when
/// [`ResolveOptions::deny_warnings`] is set — returns [`CxfError::Validation`] instead, with the
/// graph withheld because it may be structurally unsound.
///
/// Expanding the document's tokens against its `@context` adds at most 8 MiB (8,388,608 bytes)
/// to it (GitHub issue #709). A token read through a prefix is as long as the IRI the prefix
/// binds, so each expansion is counted as its length less the length of the token as written,
/// over every `@id`, reference, `@type`, `isOfDataType` and unit IRI node, and every property
/// key that ends in `hasUnit` and is read through the `@context`, by a prefix or as a term. The
/// first expansion that does not
/// fit is refused with one [`oce_diag::DiagCode::ResourceLimitExceeded`] error whose subject is
/// the node it is written on (the token as written, for a node's own `@id`); nothing after it is
/// read, so the list holds that error and what was raised before it, sorted as every list is. A
/// token written as an absolute IRI adds nothing.
///
/// The identities the graph holds and an export writes under its blocks' instance IRIs take at
/// most 8 MiB (8,388,608 bytes; GitHub issue #807): every listing of a scalar parameter, whether
/// its class declares the name or not, every padded output of a `hasInstance` instance and every
/// input a boundary drives, each counted as the instance IRI as expanded, `.`, and the name or
/// `in` and the position. One that does not fit is refused with a
/// [`oce_diag::DiagCode::ResourceLimitExceeded`] error on the listing, the instance or the
/// boundary input, before anything is built for it, and reserves nothing; an instance whose padded
/// outputs do not fit ends the read, before lowering.
///
/// Three budgets are counted before the document is parsed, by one pass that builds nothing the
/// reader holds: the `@graph` lists at most [`MAX_DOCUMENT_NODES`] nodes, 65,536 (issue #808,
/// owner ruling of 2026-12-01); the lists the DTO models (`@type`, `S231:label`, the seven edges,
/// `S231:value`, `min`, `max` and `nominal`, with every list nested in a value's) hold at most
/// [`MAX_DOCUMENT_LIST_ELEMENTS`] elements in all, 1,048,576, the resolver's array element budget
/// (issue #847); and the document holds at most [`MAX_DOCUMENT_JSON_VALUES`] values as plain JSON,
/// 65,536 (issue #847, owner ruling of 2026-12-01): its `@context`'s members, the value
/// of every key no field models and a term of no modeled shape, with every value inside each. A
/// document past one is refused with one [`oce_diag::DiagCode::ResourceLimitExceeded`] error,
/// with no subject, naming the first crossed, before anything is built.
///
/// # Memory
/// The read holds one copy of the document (issue #808) and builds each of its values once, with
/// no buffered copy, each list held with no spare room (issue #847). What each budget costs a read
/// at most, measured (debug, a counting allocator; `docs/host-responsibilities.md` has the
/// table): the nodes (2^15 + 2^16) × 496 bytes, 48,758,784, while the node array grows (a node
/// was 672 bytes before issue #875); the lists room for 2 × 2^20 slots of 32 bytes (a value
/// since issue #864, a reference since issue #875), 67,108,864, while the largest grows and is
/// shrunk to its length, or for 2.5 × 2^20 where lists are nested in a value's, 83,886,080 (issue
/// #1502; 67,127,732 measured for a list of zeros at the budget, 95 bytes an
/// element at any size where a list was 256 before issue #847 and 215 before issue #864); the
/// values held as plain JSON their canonical text ([`JsonText`]) and 32 bytes a key no field
/// models ([`JsonMembers`]), 836,159 bytes for 100-deep maps at the budget (issue #875; each
/// non-empty object was a map node of 632 bytes before it, 41.0 MB at the budget, and before
/// issue #847 nested maps were 177 bytes a byte of document, about 1.5 GB at the 8 MiB
/// admission). The resolver expands written arrays within the same 2^20 elements. Multi-element
/// lists move into pages, released progressively on the final read. Repeated listings keep
/// expression results by position only while another read is possible, and a scalar following
/// a large array no longer doubles its table allocation (issue #886). This function does not
/// limit the length of `bytes`; the facade admits 8 MiB. For a document of at most that length
/// `docs/host-responsibilities.md` argues a bound on the memory of a read and gives the heaviest
/// documents found (issue #1502). A longer one can cost more than the bound.
///
/// # Errors
/// - [`CxfError::Validation`] carrying one `resource-limit-exceeded` error if the document crosses
///   [`MAX_DOCUMENT_NODES`], [`MAX_DOCUMENT_LIST_ELEMENTS`] or [`MAX_DOCUMENT_JSON_VALUES`] before
///   any syntax error and before any value the count reads as the parse does (a number out of
///   range, a string that is no UTF-8, nesting past 127 levels), which ends the count where it
///   ends the parse. A value the count skips is checked for syntax alone.
/// - [`CxfError::Json`] if `bytes` is not valid JSON in the CXF document shape.
/// - [`CxfError::Validation`] if resolution produced at least one error diagnostic.
pub fn import_cxf(
    bytes: &[u8],
    opts: &ResolveOptions,
) -> Result<(ModelGraph, ValidationReport), CxfError> {
    semantic::preflight(bytes)?;
    document_budget::refuse_past_budget(bytes)?;
    let doc = read_document(bytes)?;
    oce_expr::with_eval_budget(MAX_DOCUMENT_EVAL_FUEL, || {
        resolve::resolve(doc, bytes, opts)
    })
}

/// Export a [`ModelGraph`] back to a CXF JSON-LD document — the RT-2 partner of [`import_cxf`].
///
/// Accepts the flat, ground, single-root, scalar-parameter subset (the shape the resolver
/// produces for documents like the `minimal_loop` fixture) and emits the in-subset §7.4.1
/// attributes (`unit`/`quantity`/`displayUnit`/`min`/`max`) on connector ports and represented
/// boundary declarations under the Bare-Scalar Canonical wire shape. After validation, quantity,
/// computation unit and explicit bounds reflect signal agreement, including direct outputs.
/// Display units remain local. The emitted bytes are deterministic: repeated calls
/// are byte-identical.
///
/// **Round-trip (RT-2).** For an accepted graph whose class paths name registered block classes
/// (everything the resolver itself produces), the emitted bytes re-import to a `ModelGraph` that
/// renders bit-identically (Reals by IEEE-754 bits) to the **survivor cone** of the input: the
/// blocks that were not deferred, the connections whose endpoints are both survivors, and the
/// `external_inputs` entries whose connector belongs to a survivor. When nothing is deferred the
/// survivor cone *is* the whole graph, so re-import renders bit-identically to the input itself.
/// For partial exports of provenance-free graphs, equality holds over the cone — the omitted blocks
/// are gone from the document by design, and no re-import can restore them. Acceptance is what
/// makes the promise good on the single-assignment axis: an input driven by more than one
/// surviving output, or listed in `external_inputs` and also driven by a surviving output, is
/// **rejected** (§7.10) rather than emitted, because those bytes would fail
/// re-import outright rather than round-trip imperfectly. Block ids are
/// renumbered densely on re-import, so the comparison is by `instance_iri`, never by raw
/// `BlockId`. `export_with_report` is the only way to tell the two cases apart: an empty
/// `warnings` list means nothing was deferred and the round trip covers the whole resolver-produced
/// input.
///
/// Hand-built graphs may omit `boundary_inputs` while retaining `external_inputs`; this legacy
/// shape remains exportable. Its declarations emit without attributes, and re-import materializes
/// empty sidecars, so whole-graph RT-2 equality does not cover that omission. Graphs produced by
/// [`import_cxf`] always carry the represented sidecars.
///
/// Reserved `urn:oce:lowering#PassThrough.*` blocks are emitted as bare boundary edges rather
/// than `containsBlock` nodes; boundary-output nodes are re-emitted and import synthesizes the
/// lowering blocks again. Thus RT-2 holds by render identity with zero warnings even though a
/// pass-through document's `containsBlock` count is less than `ModelGraph::blocks.len()`. An empty
/// warning list does not mean the emitted document explicitly lists every internal lowering block.
///
/// **Registry admission.** Without semantic records the writer does not consult the registry.
/// A hand-built graph with the wrong port arity or an unknown class can therefore export
/// successfully and fail on re-import with `MalformedDocument` or `ClassNotFound`.
/// When the survivor cone carries records, the writer runs [`import_cxf`] with default
/// options before releasing bytes. This checks the registry and all reader budgets on
/// the flattened result. Failure returns the reader's error instead of any bytes.
///
/// Imported graphs preserve
/// the expanded root and child port identities. Only graphs without a source interface use
/// `urn:open-control:cxf-export:root` and mint missing names. A captured declaration or endpoint
/// that cannot survive export refuses the whole operation with `IoIdentityLoss`, regardless of
/// annotations. Parameter bindings are bare JSON literals;
/// Reals always carry a fractional part or exponent, so a whole-number Real never re-grounds as
/// an Integer.
///
/// Enum-carrying ordinary blocks (any `ValueType::Enum` connector or `Value::Enum` parameter) are
/// **deferred** on flat graphs without provenance: the block and its transitive downstream consumers are omitted from
/// the emitted document so the enum-free remainder can still export, and the omission is reported
/// as an [`oce_diag::DiagCode::ExportDeferred`] **warning** (non-aborting). A reserved pass-through
/// with an enum parameter still rejects because no reserved parameter has a wire representation;
/// its deferral warning precedes the error. This function **discards deferral warnings**, so a
/// caller using it alone cannot tell a complete export from one that dropped blocks; use
/// [`export_with_report`] for that. Deferral is non-aborting only while something survives it: a
/// graph whose every block is deferred has no runtime composite left to emit and is an error, not
/// an empty document.
///
/// # Memory
/// With semantic records the output is capped at 8 MiB. Otherwise there is no separate
/// output limit (issue #803). The document is written one node at a time into a buffer of
/// exactly its size, which a first pass that only counts the bytes measures, and the plan holds
/// every `@id` borrowed from the graph or in parts, so the peak is the bytes returned and a small
/// share more: measured, 1.001 times for `CDL.Reals.PID` instances listing shared parameter nodes,
/// 1.016 for many blocks, 1.026 for many minted ports, 1.034 for a `MatrixGain` whose `K` is 128 by
/// 128 (1.72 MB for 1.67 MB, where the document built in full peaked at 58.7 MB), and up to about
/// 1.16 for array elements whose paths are a dozen bytes, where the duplicate check's fixed size
/// for each `@id` counts.
///
/// The bytes, each `@id` written as it is spelled, with `B` the bytes of a block's instance IRI:
/// - each parameter, scalar or array element: `2 × (B + 1 + name) + 36 +` its value's text (a
///   Real at most 24 bytes, a string's CDL literal at most 6 times its text plus 4);
/// - each input port with no IRI of its own, as every input a boundary drives is:
///   `3 × (B + 3 + digits) +` about 73;
/// - each output port with no IRI of its own: `2 × (B + 4 + digits) +` about 62;
/// - each block: `2 × B +` its type IRI `+` about 70;
/// - each authored port, boundary and boundary-output IRI two or three times, as the document
///   spells it.
///
/// For a model the facade loads, computed from those terms, not run: the identities the reader's
/// instance path budget counts (8 MiB of parameter listings, padded outputs and boundary-driven
/// inputs, each the instance IRI, `.` and its name or position; issue #807), written at most three
/// times each, take at most 24 MiB; the blocks' `@id`s, at most 16 MiB (a document's instance
/// IRIs take at most 8 MiB: each is spelled at least twice, against the 8 MiB document or the
/// 8 MiB `@context` expansion budget); the array elements', held by the reader's array budgets,
/// about 188 MiB (2^20 Real elements whose paths take 64 MiB), or 216 MiB with string elements at
/// their budget. So about 256 MiB, where it was about 512 MiB. The rest of the document's text
/// comes on top, in proportion to the document's own bytes: each block's type IRI and keys, each
/// parameter's 36 bytes and value, about 73 bytes a minted input and 62 a padded output, and
/// authored IRIs as the document spells them; measured with short IRIs, at most 2.65 times the
/// document, so about 22 MiB at the 8 MiB admission and 12 MiB more for authored IRIs written
/// through the `@context` expansion: about 290 MiB in all. A graph [`import_cxf`] returned is
/// held to the same budgets, so the same 24 MiB and 216 MiB bound it, plus its blocks' IRIs and
/// the rest of its document's text, which grow with that document since `import_cxf` admits one
/// of any size. A hand-built graph is bounded
/// only by these terms applied to the graph: one IRI shared by `N` parameters is written `2N`
/// times, so bounding such a graph before exporting it is the host's responsibility
/// (`docs/host-responsibilities.md`).
///
/// # Errors
/// - [`CxfError::Validation`] for invalid semantic records, [`oce_diag::DiagCode::IoIdentityLoss`]
///   for lost identities or links, or [`oce_diag::DiagCode::ResourceLimitExceeded`] for
///   oversized annotated output. Annotated admission propagates [`import_cxf`] errors,
///   including [`oce_diag::DiagCode::ClassNotFound`] in [`CxfError::Validation`].
/// - [`CxfError::Validation`] with [`oce_diag::DiagCode::ExportUnsupported`] error diagnostics
///   (subject identifies the offending block, connector owner, or declared boundary node) for
///   anything outside the subset that is not an ordinary enum deferral: non-finite parameters,
///   connectors or boundary-input sidecars
///   carrying `unbounded` or a non-finite `min`/`max`/`nominal` (outside the canonical
///   subset), String-typed connectors, blocks without an `instance_iri`, external inputs
///   without a recorded boundary IRI, the same connector listed more than once in
///   `external_inputs` (re-import deduplicates the repeat, so it cannot round-trip), an input
///   sidecar duplicated by IRI, naming no external target, or carrying an attribute variant that
///   disagrees with its targets,
///   connector driven by more than one **surviving** output (§7.10 single assignment; those bytes
///   fail re-import entirely rather than come back lossy), a declared boundary output whose source
///   has no emitted child-port node or whose IRI is empty, a connection to or from a reserved
///   lowering connector,
///   a reserved pass-through block with an authored instance identity, parameters, representable
///   input attributes, or mismatched connector types,
///   structurally inconsistent wiring, or an empty (zero-block)
///   graph. The per-node checks in that list — a String connector, an out-of-subset connector
///   attribute, a missing `instance_iri`, a class path that fails the bridge round-trip, a
///   parameter defect, an external input with no boundary IRI or listed twice, a
///   multiply-driven input, an alias source with no emitted port, or a reserved connection endpoint
///   — reject only where the offender sits on a **surviving** block; a deferred ordinary block is
///   omitted and so contributes no error diagnostic of its own. Reserved shape and hidden-state
///   checks run independently of deferral because the resolver-produced lowering shape is the only
///   valid form in the reserved namespace. The whole-graph guards (an empty graph, non-dense ids)
///   and a connection that is not output→input reject either way, being attributable to no single
///   block's presence in the document. On provenance-free graphs, partial deferral warns;
///   total deferral leaves no runtime block and returns `ExportUnsupported`. Loss of a captured
///   endpoint instead returns `IoIdentityLoss` for either extent of deferral.
///   A reserved block carrying hidden state rejects independently
///   of deferral. Never panics.
/// - [`CxfError::Validation`] whose last diagnostic is one
///   [`oce_diag::DiagCode::ResourceLimitExceeded`] error, with no subject, when the export's
///   findings and deferral warnings together pass 8 MiB of message and subject text (the
///   [`oce_diag::DiagnosticList`] budget, issue #753): the findings and warnings that fit are
///   listed before it in the order raised, and it counts the rest, which are never built. That
///   error makes the export a refusal even when everything left out was a warning.
/// - [`CxfError::Json`] if document serialization itself fails.
pub fn export(model: &ModelGraph) -> Result<Vec<u8>, CxfError> {
    let (bytes, _warnings) = export::document_bytes(model)?;
    Ok(bytes)
}

/// The result of [`export_with_report`]: the emitted CXF bytes plus the deferral warnings
/// (empty for a fully-in-subset graph). `#[non_exhaustive]` so future report fields (e.g. a
/// deferred-block census) can land without breaking callers.
///
/// # Examples
/// ```
/// use oce_cxf::{ResolveOptions, export_with_report, import_cxf};
///
/// let (graph, _report) =
///     import_cxf(include_bytes!("../tests/fixtures/minimal_loop.jsonld"),
///                &ResolveOptions::default()).unwrap();
/// let report = export_with_report(&graph).unwrap();
/// assert!(!report.bytes.is_empty());
/// // minimal_loop carries no enum, so no deferral warnings are emitted.
/// assert!(report.warnings.is_empty());
/// ```
#[must_use = "the report can hold warnings about blocks that the document leaves out: read `warnings`"]
#[derive(Debug)]
#[non_exhaustive]
pub struct ExportReport {
    /// The emitted CXF JSON-LD document bytes (deterministic; a fixpoint of `import ∘ export`
    /// for the enum-free survivor cone).
    pub bytes: Vec<u8>,
    /// The [`oce_diag::DiagCode::ExportDeferred`] warnings naming every deferred block (empty
    /// when the whole graph was inside the export subset), all of them: warnings past the list's
    /// 8 MiB of text make the export an error instead. Always `Warning` severity — never an
    /// error, so a non-`Err` result here does not imply a clean graph.
    pub warnings: Vec<oce_diag::Diagnostic>,
}

/// Export a [`ModelGraph`] and surface the deferral warnings — the non-discarding partner of
/// [`export()`]. The `bytes` are identical to what [`export()`] returns for the same graph; the
/// `warnings` carry every [`oce_diag::DiagCode::ExportDeferred`] diagnostic naming a deferred
/// block (an enum-carrying block plus its transitive downstream consumers). Use this when a host
/// needs to know which blocks were omitted; use [`export()`] when it does not.
///
/// What it holds while it writes, and what bounds it, is as for [`export()`] (its `# Memory`).
///
/// # Errors
/// - The same identity, semantic and annotated reader admission errors as [`export()`],
///   including [`CxfError::Validation`] for an unregistered surviving class with records.
/// - [`CxfError::Validation`] with [`oce_diag::DiagCode::ExportUnsupported`] error diagnostics
///   for any error-severity subset failure (same surface as [`export()`]), with the deferral
///   warnings raised before them. Total deferral that loses a captured endpoint reports
///   [`oce_diag::DiagCode::IoIdentityLoss`] instead, even without annotations.
/// - [`CxfError::Validation`] ending in one [`oce_diag::DiagCode::ResourceLimitExceeded`]
///   error when the findings and warnings pass the list's 8 MiB of text (issue #753), as for
///   [`export()`]: so this never returns `Ok` with warnings left out.
/// - [`CxfError::Json`] if document serialization itself fails.
pub fn export_with_report(model: &ModelGraph) -> Result<ExportReport, CxfError> {
    let (bytes, warnings) = export::document_bytes(model)?;
    Ok(ExportReport { bytes, warnings })
}
