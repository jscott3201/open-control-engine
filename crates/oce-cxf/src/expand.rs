//! JSON-LD `@context` expansion of a CXF document's identity and typing tokens (doc 04 R-3).
//!
//! One uniform pre-resolve pass, run by `resolve()` in place on the DTO `import_cxf` parsed (on a
//! working clone until issue #808) before the `@id` index is built, so compact and expanded
//! spellings of the same subject IRI key the same
//! point, block, model, and datatype. The pass transforms the typed DTO slots only, in three
//! classes:
//!
//! - **Identity slots** — every [`Node`] `@id` and every [`IriRef`] in `containsBlock`,
//!   `hasInput`, `hasOutput`, `hasParameter`, `hasConstant`, `isConnectedTo`, and
//!   `hasInstance`. A whole-token term never substitutes. A CURIE with a
//!   declared prefix expands, and the JOINED result must itself pass [`is_absolute_iri`]
//!   — a whitespace-bearing suffix (`ex:c d`) refuses even under a declared prefix, so
//!   expansion never mints a key the engine's own importer would refuse. A token whose
//!   first `:` is followed by `//` is never CURIE-split (per JSON-LD 1.1 §4.1.5, Compact
//!   IRIs, such a value is interpreted as an IRI rather than CURIE-expanded, so it can
//!   never be prefix-rescued); it and every undeclared-prefix token survive as written
//!   only when they are themselves syntactically absolute IRIs — the same
//!   [`is_absolute_iri`] predicate a `@context` binding value must pass, so a spelling
//!   refused as a binding can never load as a durable identity on those arms.
//!   Everything else — no `:` at all, a prefix that is not an RFC 3986 scheme on either
//!   arm (`:x`, `2024:x`, `2024://x`), or a valid scheme whose remainder is empty or
//!   carries whitespace (`ab:`, `ab:c d`) — has no canonical absolute form and — `@base`
//!   being a refused construct, below — is refused with [`DiagCode::RelativeIri`], because
//!   a node the document cannot name canonically has no identity to key on. An **empty**
//!   `@id` is left alone: the resolver's own `MissingConnectorId` arm owns that case.
//! - **Typing slots** — every `@type` value and the `isOfDataType` reference: these also
//!   accept whole vocabulary terms ([`typing_tokens`]). A typing token that
//!   expands to no absolute IRI is refused with [`DiagCode::RelativeIri`], as an identity token
//!   is (issue #636, owner rulings of 2026-11-28 and 2026-12-01): a bare class path
//!   (`CDL.Reals.Add`), a scheme-invalid prefix (`2024:x`, `2024://x`, `:x`), whitespace anywhere.
//!   Before it, and each ending the checks of its token, come the refusals of a CXF invisible
//!   character in it (`MalformedDocument`, issues #641 and #828), of an S231 term or look-alike
//!   once its surrounding whitespace is trimmed (`MalformedDocument`, GitHub #587, issue #636), of
//!   the namespace written through release 0.4.0, an `https:` spelling, any other near miss of
//!   the S231 namespace or the prefix `S231` in another letter case
//!   (`VocabularyNamespaceMismatch`, [`vocabulary_namespace`]), and of a term of the S231
//!   namespace the vocabulary does not hold (`MalformedDocument`, or `ClassNotFound` for a CDL
//!   block class the registry lacks; GitHub #620, [`vocabulary_terms`]). An absolute IRI in
//!   another namespace is the readers' to judge: a leaf's class by the text after its last `#`
//!   (`ClassNotFound` when the registry lacks it). A foreign primitive datatype is refused
//!   even on a parameter the resolver would not read (`UnresolvedReference`).
//!
//! - **Unit IRI nodes** — a `unit` or `displayUnit` written as an IRI node
//!   ([`crate::dto::TermAttr::Iri`]), under any key that names the property (issue #631, design
//!   note `docs/design/unit-spellings.md`, decision 2). Its `@id` is expanded as an identity
//!   and the expanded IRI is looked up in the closed
//!   unit table ([`crate::unit_iri`]). A mapped one becomes the unit string it stands for, so every later
//!   stage reads `K` whether the document wrote `"K"` or `{"@id": "unit:K"}`. An unmapped one
//!   keeps its IRI node, with the expanded IRI where it has one, and is refused where the node is
//!   read ([`crate::resolve`]'s term-shape rule, `non-subset-construct`). A term the shape
//!   rule refuses for another reason (a key beside `@id`, a blank `@id`, a
//!   CXF invisible character) is left exactly as written, so that refusal quotes the authored
//!   text. `quantity` uses the expanded IRI without a table lookup. See [`read_unit_iris`].
//!
//! Deliberately excluded from expansion: the `@type` annotation
//! inside typed literals (an XSD datatype, not a graph identity, held to absolute form as written
//! and refused as `RelativeIri` otherwise, issue #612), and the lossless passthrough
//! (`other`) maps. Their enclosing modeled objects are still checked for a direct `@context`, which
//! is refused rather than applied. The remaining semantic payload body is carried verbatim for
//! re-emit (`_spec/05` R-SEM-6). A generic JSON walk over `@id` keys would violate these
//! exclusions at once.
//!
//! `@context` handling: the supported form is an **inline prefix map** — a single map, or a
//! list of maps merged in order (JSON-LD context processing order). A term a later map of the list
//! binds to an IRI other than the one an earlier map bound it to is refused as
//! `NonSubsetConstruct`, one diagnostic per term, where JSON-LD lets the later binding win; a term
//! bound again to the same IRI, byte for byte, is accepted (issue #902, owner ruling of
//! 2026-12-04; see [`context_list_rebinding`] for what "the same IRI" is). Within a map, `@base`,
//! `@import`, and `@vocab` are refused as `NonSubsetConstruct`: all change identity semantics this
//! engine does not implement, and skipping them silently
//! would reintroduce the exact spelling-dependent-identity hazard this pass exists to close.
//! Every other `@` entry (`@version`, `@protected`, …) is refused too. An empty term or one
//! with a leading or trailing colon is
//! refused as `MalformedDocument` (JSON-LD 1.1 calls it an invalid term definition) and the term
//! `_` as `NonSubsetConstruct` (JSON-LD 1.1 reads a `_:` token as a blank node, never through a
//! term), each before its value is read (issue #612). Otherwise a non-`@` key with
//! a simple-string value declares a prefix term, and that value must itself be a syntactically
//! absolute IRI (see [`is_absolute_iri`]) or the binding is refused as `NonSubsetConstruct` —
//! a prefix bound to a relative value would smuggle relative identities past the per-token
//! guard. A value that is a compact IRI through another active prefix is also refused: recursive
//! context-term expansion is outside the subset, and retaining the compact spelling would split
//! canonical identity. Any other value shape is refused as `MalformedDocument`, and so is a term
//! whose name, or whose absolute IRI, carries a CXF invisible character (issue #691):
//! every token read through it would carry a character no reader can see. A term **spelled
//! as an IRI or a compact IRI** (a `:` anywhere but first or last, or a `/` anywhere) must bind its
//! own expansion, or it is refused as `MalformedDocument`: a whole-token term match wins over
//! every other reading, so `"S231:ExtensionBlock": "http://example.org#Foo"` would redirect that
//! type everywhere in the document, which JSON-LD 1.1 refuses as an invalid IRI mapping (GitHub
//! issue #591; see [`iri_shaped_term_refusal`]). Such a term must still bind its own expansion
//! once the whole context is merged, or it is refused as `NonSubsetConstruct`: a later map of a
//! list may bind the prefix it was read through for the first time, which JSON-LD allows (see
//! [`rebound_term_refusals`]); one that binds that prefix to a different IRI is refused for the
//! prefix too. A **remote
//! context** — the whole `@context` a string IRI, or a string element inside the list — is refused
//! as `NonSubsetConstruct`: a deterministic embedded engine dereferences nothing at load.
//! A direct `@context` on any `@graph` node, followed identity/typing reference, or modeled
//! value/term object is also refused as `NonSubsetConstruct`, regardless of its value shape.
//! Applying only the document context while silently retaining a scoped context would let the
//! author and engine assign different identities or datatypes to the same semantic value.
//! Context-shape validation runs BEFORE slot expansion and its refusals return alone, so a
//! `RelativeIri` refusal's "declares no @base" clause is literally true whenever it fires.
//!
//! A well-formed context is then held to the one S231 namespace this engine reads
//! ([`vocabulary_namespace`]): `S231` bound to any other IRI, or any prefix bound to the namespace
//! written through release 0.4.0, is refused as `VocabularyNamespaceMismatch`.
//!
//! **What expansion costs** (GitHub issue #709). A token read through a prefix is as long as the
//! IRI the prefix binds, and the document sets both that length and the number of tokens. So a
//! token is read in place ([`token_expansion`]): classifying it, comparing its expansion with a
//! namespace or with a term's mapping, and finding it relative copy nothing. An expansion this
//! pass keeps is joined through one [`ExpansionBudget`] for the document ([`expansion_budget`]),
//! which holds what expansion adds, each expansion's length less its token's, to 8 MiB. The first
//! expansion that does not fit is refused as `ResourceLimitExceeded`, naming the token and its
//! node, and the pass reads nothing after it: it raises what it raised before that token, then
//! that one error (the resolver sorts the list it returns, as it sorts every list).

use std::collections::BTreeSet;

use oce_diag::{DiagCode, Diagnostic};

use crate::authored_diagnostics::AuthoredDiagnostics;
use crate::dto::{Context, CxfDocument, IriRef, Node, OneOrMany, TermAttr};
use crate::excerpt::quoted;
use crate::format_controls::{describe, first_invisible};
use crate::json_text::JsonText;
use crate::resolve::term_shape;
use crate::unit_iri::unit_of_iri;

#[path = "context_list_rebinding.rs"]
mod context_list_rebinding;
#[path = "context_scope.rs"]
mod context_scope;
#[path = "expansion_budget.rs"]
mod expansion_budget;
#[path = "malformed_key.rs"]
mod malformed_key;
#[path = "property_keys.rs"]
mod property_keys;
#[path = "quantity_kind.rs"]
mod quantity_kind;
#[path = "token_expansion.rs"]
mod token_expansion;
#[path = "typing_tokens.rs"]
mod typing_tokens;
#[path = "unread_modeled_key.rs"]
mod unread_modeled_key;
#[path = "unread_qudt_has_unit.rs"]
mod unread_qudt_has_unit;
#[path = "vocabulary_namespace.rs"]
mod vocabulary_namespace;
#[path = "vocabulary_terms.rs"]
mod vocabulary_terms;
pub(crate) use vocabulary_terms::{Role, node_role};

use context_list_rebinding::ListBindings;
use expansion_budget::{ExpansionBudget, Site};
#[cfg(test)]
use token_expansion::expand_token;
use token_expansion::{Expansion, Iri, PrefixTable, expand_curie, is_absolute_iri};

/// Layer A retains authored keys. Consult the import bindings only where a pass-through
/// value could lose an integer spelling. Context diagnostics belong to import.
pub(crate) fn check_literal_tokens(doc: &mut CxfDocument, bytes: &[u8]) -> Result<(), Diagnostic> {
    let aliases = doc.graph.iter().any(|node| !node.other.is_empty())
        && crate::integer_tokens::may_need_check(bytes);
    let table = if aliases {
        prefix_table(&doc.context, &mut AuthoredDiagnostics::new())
    } else {
        PrefixTable::new()
    };
    crate::integer_tokens::check(doc, bytes, aliases, |key| {
        property_keys::modeled_key(key, &table)
    })
}

/// Expand a copy of `doc`'s identity and typing tokens against its own `@context`, leaving `doc`
/// as it was: [`expand_owned`] on a clone, for the tests that read a document after expanding it.
#[cfg(test)]
pub(crate) fn expand_document(
    doc: &CxfDocument,
    raw: Option<&[u8]>,
) -> Result<CxfDocument, AuthoredDiagnostics> {
    expand_owned(doc.clone(), raw)
}

/// Keep just the declaration sites during lowering. Copy exact tokens only after
/// resolver scratch and the parsed document have been released.
#[derive(Default)]
pub(crate) struct Sources {
    table: PrefixTable,
    kinds: std::collections::HashMap<usize, String>,
    pub(crate) declared: Vec<bool>,
    pub(crate) sites: Vec<(usize, usize, usize)>,
}

impl Sources {
    pub(crate) fn collect(
        self,
        raw: &[u8],
        graph: &mut oce_model::ModelGraph,
    ) -> Result<(), Diagnostic> {
        let mut sites = self.sites.into_iter().peekable();
        if sites.peek().is_some() {
            crate::integer_tokens::visit_properties(
                raw,
                self.declared.len(),
                |index, key, token| {
                    while sites.peek().is_some_and(|site| site.0 < index) {
                        sites.next();
                    }
                    let Some(&(node, group, slot)) = sites.peek() else {
                        return;
                    };
                    if node != index {
                        return;
                    }
                    let field = if self.kinds.get(&index).is_some_and(|k| k == key) {
                        "quantity"
                    } else if let Some(field) = signal_field(key, &self.table) {
                        field
                    } else {
                        return;
                    };
                    graph.signals[group][slot]
                        .declarations
                        .push(oce_model::SignalDeclaration {
                            field,
                            key: key.into(),
                            token: token.into(),
                        });
                },
            )?;
        }
        graph.signals.sort_by(|a, b| a[0].iri.cmp(&b[0].iri));
        Ok(())
    }
}

fn signal_field(key: &str, table: &PrefixTable) -> Option<&'static str> {
    property_keys::modeled_key(key, table).filter(|term| {
        matches!(
            *term,
            "unit" | "quantity" | "displayUnit" | "min" | "max" | "nominal" | "unbounded"
        )
    })
}

#[cfg(test)]
pub(crate) fn expand_owned(
    doc: CxfDocument,
    raw: Option<&[u8]>,
) -> Result<CxfDocument, AuthoredDiagnostics> {
    expand_with_sources(doc, raw, &mut Sources::default())
}

/// Expand `doc`'s identity and typing tokens against its own `@context`, in place.
///
/// Returns the expanded document the resolver keys on, or every refusal diagnostic when
/// any identity token cannot be canonicalized, a non-keyword `@context` term is not a simple
/// string IRI, or a scoped context appears on an `@graph` node, followed reference, or modeled
/// value/term object. The document is the one [`crate::import_cxf`] parsed and nothing else reads
/// it, so it is expanded where it is rather than on a working clone (issue #808: the clone was a
/// second copy of every node for the whole read). R-3's "retain the raw string" lives in the
/// authored bytes, which the caller keeps, not in the resolved graph.
///
/// `raw` is the authored JSON `doc` was parsed from, when the caller has it. Property-key
/// normalization reads it, in one pass, for what the DTO cannot show: a key a node writes twice,
/// a compact key the DTO dropped (an explicit `null` or `[]`), and the value of a key that
/// names a modeled property in another spelling, as written (issue #890). Without it a node
/// with such a key is refused.
pub(crate) fn expand_with_sources(
    doc: CxfDocument,
    raw: Option<&[u8]>,
    sources: &mut Sources,
) -> Result<CxfDocument, AuthoredDiagnostics> {
    let mut context_diags = AuthoredDiagnostics::new();
    let table = prefix_table(&doc.context, &mut context_diags);
    if context_diags.is_empty()
        && let Some(bytes) = raw
        && let Err(error) = crate::semantic::placement(&doc, bytes, &table)
    {
        context_diags.push_with_source(error, None);
    }
    let mut expanded = doc;
    // A well-formed `@context` must spell the S231 vocabulary in the one namespace this engine
    // reads (GitHub #527). The check needs the whole prefix table, so a document whose context
    // shape is already refused reports only those refusals.
    if context_diags.is_empty() {
        vocabulary_namespace::check_bindings(&table, &mut context_diags);
    }
    // Non-compact spellings of modeled properties move into their typed fields first, so the
    // scoped-context refusal and every later stage read one spelling (issue #383). A document
    // whose `@context` is already refused is not normalized: its prefix table may be partial,
    // and its refusal list stays exactly the context refusals.
    // One budget for the whole pass: what a key read through a prefix adds and what every
    // identity and typing token adds are charged together (GitHub issue #709).
    let mut budget = ExpansionBudget::new();
    if context_diags.is_empty() {
        property_keys::normalize(&mut expanded, &table, raw, &mut budget, &mut context_diags);
    }
    // A key whose expansion did not fit is refused, and nothing after it is read, the scoped
    // contexts included.
    if !budget.has_ended() {
        context_scope::collect_refusals(&expanded, &mut context_diags);
    }
    if !context_diags.is_empty() {
        // Context-shape and property-key refusals return alone, before any slot is inspected:
        // whenever the slot pass below reports `RelativeIri`, "declares no @base" is literally
        // true, because a document declaring one was already refused here.
        return Err(context_diags);
    }
    let mut diags = AuthoredDiagnostics::new();
    for node in &mut expanded.graph {
        expand_node(node, &table, &mut budget, &mut diags);
        if budget.has_ended() {
            // The expansion that did not fit is refused, and nothing after it is read. Every
            // reader below returns at once on an ended budget, so this only spares the walk.
            break;
        }
    }
    let mut kinds = std::collections::HashMap::new();
    if diags.is_empty() {
        quantity_kind::read(&mut expanded, &table, &mut budget, &mut diags, &mut kinds);
    }
    if diags.is_empty()
        && let Some(raw) = raw
    {
        sources.declared.resize(expanded.graph.len(), false);
        let result =
            crate::integer_tokens::visit_properties(raw, expanded.graph.len(), |index, key, _| {
                let kind = kinds.get(&index);
                if let Some(field) = signal_field(key, &table) {
                    if field == "quantity" && kind.is_some() {
                        // The DTO drops an explicit null, but it is still a dual spelling.
                        diags.raise(|| {
                            Diagnostic::error(
                                DiagCode::MalformedDocument,
                                "duplicate quantity declaration",
                            )
                            .with_subject(oce_diag::quoted_identifier(&expanded.graph[index].id))
                        });
                    }
                } else if !kind.is_some_and(|k| k == key) {
                    return;
                }
                sources.declared[index] = true;
            });
        if let Err(error) = result {
            diags.push(error);
        }
        sources.table = table;
        sources.kinds = kinds;
    }
    if diags.is_empty() {
        Ok(expanded)
    } else {
        Err(diags)
    }
}

/// The published namespace and its reserved compact spelling when no binding was supplied.
pub(crate) fn s231_term(token: &str) -> Option<&str> {
    token
        .strip_prefix(crate::export::S231_CONTEXT_IRI)
        .or_else(|| token.strip_prefix("S231:"))
}

/// Build the prefix/term table from the document `@context`: a single inline map, or a list of
/// inline maps merged in order. Remote references, `@base`, `@import`, `@vocab`, malformed term
/// values, a term spelled as an IRI that does not bind its own expansion, and a term a later map
/// of a list binds to a different IRI (issue #902) are refused — see the module docs for why each
/// is a refusal rather than a skip.
pub(crate) fn prefix_table(context: &Context, diags: &mut AuthoredDiagnostics) -> PrefixTable {
    let mut table = PrefixTable::new();
    let mut list = ListBindings::default();
    match context {
        Context::Map(map) => merge_context_entries(map.iter(), &mut table, None, diags),
        Context::List(entries) => {
            for (position, entry) in entries.iter().enumerate() {
                if let Some(map) = entry.members() {
                    let at = Some((position, &mut list));
                    merge_context_entries(map.iter(), &mut table, at, diags);
                } else if let Some(reference) = entry.as_string() {
                    diags.raise_on(&reference, || remote_context_refusal(&reference));
                } else {
                    diags.raise(|| {
                        Diagnostic::error(
                            DiagCode::MalformedDocument,
                            format!(
                                "@context list entry must be an inline map, got `{}`",
                                quoted(entry.as_str())
                            ),
                        )
                    });
                }
            }
        }
        Context::Iri(reference) => diags.raise_on(reference, || remote_context_refusal(reference)),
    }
    list.refuse(diags);
    rebound_term_refusals(&table, diags);
    table
}

/// The refusal for a remote `@context` reference (a string IRI in either context shape).
fn remote_context_refusal(reference: &str) -> Diagnostic {
    let reference = oce_diag::quoted_identifier(reference);
    Diagnostic::error(
        DiagCode::NonSubsetConstruct,
        format!(
            "@context references the remote context `{reference}`; a deterministic embedded \
             engine cannot dereference remote contexts at load — inline the bindings as a \
             prefix map"
        ),
    )
    .with_subject(reference)
}

/// Merge one inline context map's entries into `table`. A map binds a term once (the parse
/// refuses a term bound twice in one map: issues #898 and #899). `list` is the map's position in a
/// `@context` list and the list's bindings so far, or `None` for a `@context` that is one map: a
/// binding a map of a list makes replaces one an earlier map made, as JSON-LD merges a list, and
/// one that binds the term to a different IRI is recorded there and refused once the list is read
/// (issue #902; [`context_list_rebinding`]).
fn merge_context_entries<'a>(
    entries: impl Iterator<Item = (&'a str, &'a JsonText)>,
    table: &mut PrefixTable,
    mut list: Option<(usize, &mut ListBindings)>,
    diags: &mut AuthoredDiagnostics,
) {
    let entries: Vec<_> = entries.collect();
    let local_terms: BTreeSet<&str> = entries.iter().map(|(term, _)| *term).collect();
    for &(term, value) in &entries {
        if term == "@base" || term == "@import" || term == "@vocab" {
            // These keywords change identity semantics this engine does not implement.
            // Skipping them silently would be the spelling-dependent-identity hazard again:
            // the document means one set of subject IRIs, the engine would key another.
            diags.push(
                Diagnostic::error(
                    DiagCode::NonSubsetConstruct,
                    format!(
                        "@context declares `{term}`, which changes identity semantics this \
                         engine does not implement; write prefix terms or absolute IRIs \
                         instead"
                    ),
                )
                .with_subject(term.to_owned()),
            );
            continue;
        }
        if let Some(found) = first_invisible(term) {
            diags.raise_on(term, || invisible_in_context(term, "its name", found));
            continue;
        }
        if term.starts_with('@') || term.starts_with(':') || term.ends_with(':') {
            diags.raise_on(term, || {
                let shown = oce_diag::quoted_identifier(term);
                let (code, reason) = if term.starts_with('@') {
                    (
                        DiagCode::NonSubsetConstruct,
                        "directives and keyword redefinitions are not supported",
                    )
                } else {
                    (
                        DiagCode::MalformedDocument,
                        "term names cannot start or end with a colon",
                    )
                };
                Diagnostic::error(
                    code,
                    format!("@context entry `{shown}` is invalid: {reason}"),
                )
                .with_subject(shown)
            });
            continue;
        }
        // An empty term and the term `_` are refused before their value is read (issue #612).
        if term.is_empty() {
            diags.raise(empty_term_refusal);
            continue;
        }
        if term == "_" {
            diags.raise(|| blank_node_term_refusal(value));
            continue;
        }
        // A string is read out of its text; any other value is quoted as written.
        let string = value.as_string();
        match string.as_ref() {
            Some(iri) => {
                // Held to an IRI that would otherwise be bound: one that is refused for its form
                // keeps that refusal alone.
                let invisible = first_invisible(iri).filter(|_| is_absolute_iri(iri));
                if let Some(found) = invisible {
                    diags.raise_on(term, || {
                        let part =
                            format!("the IRI it binds, `{}`", oce_diag::quoted_identifier(iri));
                        invisible_in_context(term, &part, found)
                    });
                } else if let Some(prefix) = nested_compact_prefix(iri, &local_terms, table) {
                    diags.raise_on(term, || {
                        let (term, iri, prefix) = (
                            oce_diag::quoted_identifier(term),
                            oce_diag::quoted_identifier(iri),
                            oce_diag::quoted_identifier(prefix),
                        );
                        Diagnostic::error(
                            DiagCode::NonSubsetConstruct,
                            format!(
                                "@context term `{term}` binds the nested compact IRI `{iri}` \
                                 through prefix `{prefix}`; nested compact-IRI term definitions \
                                 are not supported — bind the expanded absolute IRI instead"
                            ),
                        )
                        .with_subject(term)
                    });
                } else if is_absolute_iri(iri) {
                    if !binds_own_expansion(term, iri, table) {
                        // A context may define any number of such terms through one long
                        // prefix, so the refusal, which quotes the term's expansion in place,
                        // is built only while the list has room for it (GitHub issue #709).
                        diags.raise_on(term, || iri_shaped_term_refusal(term, iri, table));
                    } else if let Some((position, bindings)) = list.as_mut() {
                        bindings.bind(table, term, iri, *position);
                    } else {
                        table.insert(term.to_owned(), iri.clone());
                    }
                } else {
                    // A prefix bound to a non-absolute value would concatenate every CURIE under
                    // it into a RELATIVE identity that the per-token guard cannot see (the joined
                    // token contains a `:` from the CURIE spelling), defeating the canonical-key
                    // contract. Refuse the binding itself, up front.
                    diags.raise_on(term, || {
                        let (term, iri) = (
                            oce_diag::quoted_identifier(term),
                            oce_diag::quoted_identifier(iri),
                        );
                        Diagnostic::error(
                            DiagCode::NonSubsetConstruct,
                            format!(
                                "@context term `{term}` binds `{iri}`, which is not an absolute \
                                 IRI; a prefix must bind an absolute IRI (a scheme, `:`, then a \
                                 nonempty remainder with no whitespace)"
                            ),
                        )
                        .with_subject(term)
                    });
                }
            }
            None => diags.raise_on(term, || {
                let (term, value) = (oce_diag::quoted_identifier(term), quoted(value.as_str()));
                Diagnostic::error(
                    DiagCode::MalformedDocument,
                    format!(
                        "@context term `{term}` must map to a simple string IRI, \
                         got `{value}`"
                    ),
                )
                .with_subject(term)
            }),
        }
    }
}

/// The refusal of the `@context` term `term`, whose `part` (its name, or the IRI it binds)
/// carries the CXF invisible character `found` (issue #691; owner ruling of 2026-11-28).
///
/// Every key, typing token and `@id` read through the term would carry a character no reader can
/// see, and none of them writes it: refused once, where the context is read. Authored text is
/// quoted as an identifier with the character escaped, and the term is the
/// subject in the same form (issue #830): a document sets neither the size of the diagnostic nor
/// the characters in it.
fn invisible_in_context(term: &str, part: &str, found: char) -> Diagnostic {
    let quoted = oce_diag::quoted_identifier(term);
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "@context term `{quoted}` carries {} in {part}, which no reader can see; every token \
             read through the term would carry it; write the term without invisible characters",
            describe(found),
        ),
    )
    .with_subject(quoted)
}

/// The refusal of an empty `@context` term (issue #612): JSON-LD 1.1 refuses it ("If term is the
/// empty string (""), an invalid term definition error has been detected", Create Term
/// Definition, step 2), and through it a token with an empty prefix (`:x`), which no other reading
/// makes absolute, would expand. `malformed-document`, subject the empty term.
fn empty_term_refusal() -> Diagnostic {
    Diagnostic::error(
        DiagCode::MalformedDocument,
        "@context term `` is empty; JSON-LD 1.1 refuses an empty term (Create Term Definition, \
         step 2: an invalid term definition), and through it a token with an empty prefix (`:x`) \
         would expand; remove the term",
    )
    .with_subject(String::new())
}

/// The refusal of the `@context` term `_`, bound to `value` (issue #612): JSON-LD 1.1 reads a
/// value that begins `_:` as a blank node identifier, never through a term (IRI Expansion), and
/// this engine reads no blank node, so a `_:` token read through the term would mean what no
/// JSON-LD processor reads it as. `non-subset-construct`, subject `_`; the binding is quoted as an
/// excerpt.
fn blank_node_term_refusal(value: &JsonText) -> Diagnostic {
    let binding = match value.as_string() {
        Some(iri) => format!("binds `{}`", oce_diag::quoted_identifier(&iri)),
        None => "is defined".to_owned(),
    };
    Diagnostic::error(
        DiagCode::NonSubsetConstruct,
        format!(
            "@context term `_` {binding}; JSON-LD 1.1 reads a `_:` token as a blank node \
             identifier, never through a term, and blank nodes are outside the subset this engine \
             reads; remove the term"
        ),
    )
    .with_subject("_".to_owned())
}

/// Whether a term name has the form of an IRI or a compact IRI in JSON-LD 1.1's sense: it
/// contains a colon anywhere but as its first or last character, or a slash anywhere (JSON-LD 1.1
/// Processing Algorithms, Create Term Definition, step 14.2.4).
fn is_iri_shaped_term(term: &str) -> bool {
    term.contains('/')
        || term
            .char_indices()
            .any(|(at, c)| c == ':' && at > 0 && at + 1 < term.len())
}

/// The refusal for a term spelled as an IRI or compact IRI that binds anything but its own
/// expansion where it is defined (GitHub issue #591).
///
/// A whole-token term match wins for vocabulary tokens ([`token_expansion::expand_token`]), so a
/// context entry `"S231:ExtensionBlock": "http://example.org#Foo"` (or one keyed by the full IRI)
/// would make every `S231:ExtensionBlock` in the document mean `Foo`: a `@type`, an
/// `isOfDataType` or a full-IRI property key redirected by the document itself. JSON-LD 1.1
/// forbids exactly this. Create Term Definition, step 14.2.4, reads: "If the term contains a
/// colon (`:`) anywhere but as the first or last character of term, or if it contains a slash
/// (`/`) anywhere: ... If the result of IRI expanding term using local context, and defined, is
/// not the same as the IRI mapping of definition, an invalid IRI mapping error has been detected
/// and processing is aborted."
///
/// The term's own expansion is [`own_expansion`] against the terms in force. Both `@context`
/// shapes use key-sorted `JsonMembers`, independent of `serde_json`'s `preserve_order` feature.
/// Thus even when the term is written first, a prefix is a proper prefix of its
/// term's name, so the prefix a term reads through is merged before the term, as JSON-LD's
/// dependency resolution on the local context would have it. A term that binds its own expansion
/// changes nothing and is accepted (an absolute IRI bound to itself among them, which JSON-LD's
/// step 14 skips). A term with no expansion of its own (`a/b`, a relative reference) can bind
/// nothing. A name with `@` never reaches here: it is a keyword or has a keyword's form, and is
/// refused. [`rebound_term_refusals`] then judges the accepted terms
/// against the whole context.
fn iri_shaped_term_refusal(term: &str, iri: &str, table: &PrefixTable) -> Diagnostic {
    let reading = match own_expansion(term, table) {
        Some(own) => format!("its own expansion is `{}`", own.excerpt()),
        None => "it has no expansion of its own".to_owned(),
    };
    let (term, iri) = (
        oce_diag::quoted_identifier(term),
        oce_diag::quoted_identifier(iri),
    );
    Diagnostic::error(
        DiagCode::MalformedDocument,
        format!(
            "@context term `{term}` is spelled as an IRI but binds `{iri}`, and {reading}; \
             JSON-LD 1.1 refuses this as an invalid IRI mapping (Create Term Definition, step \
             14.2.4), because the document could then redirect that spelling wherever it \
             appears"
        ),
    )
    .with_subject(term)
}

/// Whether `term` may bind `iri`: it is not spelled as an IRI ([`is_iri_shaped_term`]), or `iri`
/// is its own expansion against `table`. The expansion is compared in place, never joined: a
/// context may define a term per few bytes through a prefix bound to an IRI of any length.
fn binds_own_expansion(term: &str, iri: &str, table: &PrefixTable) -> bool {
    !is_iri_shaped_term(term) || own_expansion(term, table).is_some_and(|own| own.is(iri))
}

/// Refuse every term of the finished `table` spelled as an IRI whose own expansion under the whole
/// context is no longer its mapping (GitHub issue #591), in term order.
///
/// A later map of a list context may bind the prefix a term was read through, and JSON-LD keeps the
/// term's mapping when it does. (A later map that binds the prefix to a different IRI than an
/// earlier one did is refused for the prefix as well, by [`context_list_rebinding`]; this refuses
/// the term, in a diagnostic of its own.) The spelling would then read one way as a whole token and
/// another everywhere else: `[{"S231": <hostile>, "S231:ExtensionBlock": <hostile>ExtensionBlock},
/// {"S231": <S231 namespace>}]` passes the definition check and the namespace check, and would
/// read a root typed `S231:ExtensionBlock` as a class of the hostile namespace. JSON-LD accepts
/// such a context; this engine refuses it as `NonSubsetConstruct`, as it refuses a nested compact
/// IRI, because a whole-token term match must never change what a token means. Only a list context
/// can trip this, since one map binds each term once and merges a prefix before its terms.
fn rebound_term_refusals(table: &PrefixTable, diags: &mut AuthoredDiagnostics) {
    for (term, iri) in table {
        if binds_own_expansion(term, iri, table) {
            continue;
        }
        diags.raise_on(term, || {
            let now = own_expansion(term, table).map_or_else(
                || "nothing".to_owned(),
                |now| format!("`{}`", now.excerpt()),
            );
            let (term, iri) = (
                oce_diag::quoted_identifier(term),
                oce_diag::quoted_identifier(iri),
            );
            Diagnostic::error(
                DiagCode::NonSubsetConstruct,
                format!(
                    "@context term `{term}` is spelled as an IRI and binds `{iri}`, its own \
                     expansion where it is defined, but a later context map binds its prefix, so \
                     the same spelling now expands to {now}; a term spelled as an IRI must bind \
                     its own expansion under the whole context, or the document could redirect \
                     that spelling wherever it appears"
                ),
            )
            .with_subject(term)
        });
    }
}

/// A term's own expansion: its spelling read as [`token_expansion::expand_token`] reads a token, without the
/// whole-token match of the term itself (a compact IRI through its prefix, an absolute IRI as
/// written), or `None` when it has no absolute reading. Nothing is copied.
fn own_expansion<'a>(term: &'a str, table: &'a PrefixTable) -> Option<Iri<'a>> {
    match expand_curie(term, table) {
        Expansion::Expanded(own) => Some(own),
        Expansion::Verbatim => Some(Iri::whole(term)),
        Expansion::Relative => None,
    }
}

/// The active prefix of a nested compact-IRI term definition, if one exists. Prefixes from earlier
/// context maps and every term in the current map are active; a `//` suffix is an absolute IRI arm,
/// not a compact IRI (JSON-LD 1.1 §4.1.5).
fn nested_compact_prefix<'a>(
    iri: &'a str,
    local_terms: &BTreeSet<&str>,
    table: &PrefixTable,
) -> Option<&'a str> {
    let (prefix, suffix) = iri.split_once(':')?;
    (!suffix.starts_with("//") && (table.contains_key(prefix) || local_terms.contains(prefix)))
        .then_some(prefix)
}

/// Expand an identity token in place; a relative token is refused with `RelativeIri`.
///
/// `owner` is `None` when the token is the node's own `@id` (the diagnostic then carries the
/// displayed token as subject) and the displayed node ID for a structural reference. The
/// expansion is joined through `budget`: one that does not fit leaves the token as written and
/// is refused there, and once the budget has ended the token is not read at all.
fn expand_identity(
    token: &mut String,
    slot: &str,
    owner: Option<&str>,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) {
    if (owner.is_none() && token.is_empty()) || budget.has_ended() {
        // An empty `@id` has its own pinned diagnostic (`MissingConnectorId`) downstream.
        return;
    }
    match expand_curie(token, table) {
        Expansion::Expanded(iri) => {
            let site = Site {
                slot,
                reference: owner.is_some()
                    && !matches!(slot, "S231:unit" | "S231:displayUnit" | "S231:quantity"),
                node: owner,
            };
            if let Some(iri) = budget.expand(iri, token, site, diags) {
                *token = iri;
            }
        }
        Expansion::Verbatim => {}
        // One node may carry any number of relative references, each refused about the same
        // `@id`, so the refusal is built only while the list has room for it (GitHub issue #695).
        Expansion::Relative => diags.raise(|| {
            let token = oce_diag::quoted_identifier(token);
            let (message, subject) = match owner {
                None => (
                    format!(
                        "@id `{token}` is a relative IRI reference and the document declares \
                         no @base to resolve it against"
                    ),
                    token,
                ),
                Some("") => (
                    format!(
                        "{slot} reference `{token}` on a node without @id is a relative IRI \
                        reference and the document declares no @base to resolve it against"
                    ),
                    token,
                ),
                Some(owner) => (
                    format!(
                        "{slot} reference `{token}` on node `{owner}` is a relative IRI \
                         reference and the document declares no @base to resolve it against"
                    ),
                    owner.to_owned(),
                ),
            };
            Diagnostic::error(DiagCode::RelativeIri, message).with_subject(subject)
        }),
    }
}

/// Apply `f` to each value of a [`OneOrMany`] in place.
fn each_mut<T>(values: &mut OneOrMany<T>, mut f: impl FnMut(&mut T)) {
    match values {
        OneOrMany::None => {}
        OneOrMany::One(value) => f(value),
        OneOrMany::Many(values) => values.iter_mut().for_each(&mut f),
    }
}

/// Expand every in-scope slot of one node, until an expansion does not fit `budget`: nothing of
/// the node is read after that, so the refusal is the last diagnostic the node raises.
fn expand_node(
    node: &mut Node,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) {
    let first = diags.len();
    expand_identity(&mut node.id, "@id", None, table, budget, diags);
    // This spelling goes only to diagnostics. Expansion and all identity lookups use the DTO.
    let owner = oce_diag::quoted_identifier(&node.id);
    let mut expand_refs = |slot: &str, refs: &mut OneOrMany<IriRef>| {
        each_mut(refs, |reference: &mut IriRef| {
            expand_identity(&mut reference.id, slot, Some(&owner), table, budget, diags);
        });
    };
    expand_refs("S231:hasInput", &mut node.has_input);
    expand_refs("S231:hasOutput", &mut node.has_output);
    expand_refs("S231:hasParameter", &mut node.has_parameter);
    expand_refs("S231:hasConstant", &mut node.has_constant);
    expand_refs("S231:containsBlock", &mut node.contains_block);
    expand_refs("S231:hasInstance", &mut node.has_instance);
    expand_refs("S231:isConnectedTo", &mut node.is_connected_to);
    let mut expand_type = |slot: &str, value: &mut String| {
        let start = diags.len();
        typing_tokens::read_typing(value, slot, &owner, table, budget, diags);
        if owner.is_empty() && !budget.has_ended() {
            diags.remember_source(start, value);
        }
    };
    if let Some(types) = &mut node.r#type {
        each_mut(types, |value: &mut String| expand_type("@type", value));
    }
    if let Some(datatype) = &mut node.is_of_data_type {
        expand_type("S231:isOfDataType", &mut datatype.id);
    }
    read_unit_iris(node, &owner, table, budget, diags);
    if !budget.has_ended() {
        typing_tokens::read_literal_datatypes(node, &owner, diags);
    }
    if !node.id.is_empty() {
        diags.remember_source(first, &node.id);
    }
}

/// Read each `unit` and `displayUnit` IRI node of `node` through the closed unit table (issue
/// #631; design note `docs/design/unit-spellings.md`, decision 2).
///
/// A term's shape decides how it is read, not its key: a string or typed literal is a unit string
/// and is not touched here. An IRI node is expanded against the document `@context`
/// ([`expand_identity`]: a prefix may expand, a whole term may not)
/// and looked up with
/// [`unit_of_iri`]:
///
/// - **mapped**: the term becomes the bare unit string, the spelling the §7.10 unit gate, the
///   point list, the content id and the exporter all read;
/// - **unmapped**: the term stays an IRI node, its `@id` replaced by the expanded IRI where the
///   token expanded, so the refusal raised where the node is read
///   ([`term_shape::unmapped_unit`]) quotes the IRI the document means and not only its compact
///   spelling.
///
/// A term the shape rule already refuses ([`term_shape::problem`]) is left as written: a blank
/// `@id` or one carrying a CXF invisible character is never expanded, even where a `@context`
/// term of that exact spelling exists, so the document cannot use a binding to launder a term no
/// reader can see. `quantity` expands the same way but skips the unit table.
///
/// Work is one expansion and one table lookup per term; nothing is dereferenced, and the one
/// expansion pass refuses a relative IRI or one that does not fit `budget`, named by its property and
/// `owner`, the display excerpt of the expanded node ID. Nothing is read once the budget has ended.
fn read_unit_iris(
    node: &mut Node,
    owner: &str,
    table: &PrefixTable,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) {
    let slots = [
        ("S231:unit", &mut node.unit),
        ("S231:displayUnit", &mut node.display_unit),
        ("S231:quantity", &mut node.quantity),
    ];
    for (property, slot) in slots {
        if budget.has_ended() {
            return;
        }
        let Some(term) = slot.as_deref_mut() else {
            continue;
        };
        // Preserve role-specific shape diagnostics. Before admitting a graph the resolver
        // checks any malformed identity no role read (`term_shape::refuse_unread_identities`).
        if !matches!(term, TermAttr::Iri { .. }) || term_shape::problem(term).is_some() {
            continue;
        }
        let TermAttr::Iri { id, .. } = term else {
            continue;
        };
        expand_identity(id, property, Some(owner), table, budget, diags);
        if !budget.has_ended()
            && property != "S231:quantity"
            && let Some(unit) = unit_of_iri(id).map(str::to_owned)
        {
            *term = TermAttr::Bare(unit);
        }
    }
}

#[cfg(test)]
#[path = "expand_nested_tests.rs"]
mod nested_tests;

#[cfg(test)]
#[path = "expand_tests.rs"]
mod tests;
