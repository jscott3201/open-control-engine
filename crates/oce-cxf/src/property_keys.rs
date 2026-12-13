//! Normalization of modeled `S231:` property keys written in a non-compact spelling (issue #383).
//!
//! The Layer-A [`Node`] DTO matches its modeled properties by the literal compact key
//! (`#[serde(rename = "S231:min")]`, …). JSON-LD lets a document write the same property as its
//! full IRI (`"http://data.ashrae.org/S231#min"`), through another prefix bound to the same
//! namespace (`"s231:min"`), or as a declared `@context` term. Those spellings used to land in the
//! opaque pass-through map, so the value was neither validated nor enforced nor exported — a
//! silent drop.
//!
//! This pass runs on the document the resolver reads, before scoped-context refusal and identity
//! expansion, so every later stage sees one spelling:
//!
//! - **The S231 namespace normalizes.** Each pass-through key is expanded against the document
//!   `@context` with the same [`super::expand_token`] the identity slots use. A key that expands
//!   to `<namespace><term>` for a term the DTO models ([`MODELED_TERMS`]) moves into that modeled
//!   field, read through the field's own serde shape. The namespace is
//!   [`crate::export::S231_CONTEXT_IRI`], the one the exporter binds and the only one a document
//!   may bind `S231` to ([`super::vocabulary_namespace`] refuses any other binding before this
//!   pass runs). A document that binds no `S231` has compact keys with no IRI at all; they are
//!   read in the same namespace.
//! - **A modeled term in a foreign namespace is refused** (`vocabulary-namespace-mismatch`): the
//!   namespace this engine wrote through release 0.4.0, the current one's `https:` spelling, and
//!   the retired one's ([`super::vocabulary_namespace::FOREIGN_NAMESPACES`]). It is not the
//!   document's property, and passing it through would drop it silently again; the message names
//!   the namespace found and the one expected.
//! - **The upstream unit spellings normalize too** (issue #631, design note
//!   `docs/design/unit-spellings.md`, decision 1). modelica-json and `CXF-Core.jsonld` write a
//!   unit as `qudt:hasUnit` and a display unit as `S231:hasDisplayUnit`, and CXF-Core's connector
//!   shapes name `S231:hasUnit`. Each is one more spelling of a modeled property
//!   ([`S231_SPELLINGS`], [`QUDT_HAS_UNIT`]): `hasUnit` in the S231 namespace or in either QUDT
//!   schema namespace ([`QUDT_SCHEMA_NAMESPACES`]: `#` as the translations bind `qudt`, `/` as
//!   QUDT and CXF-Core do) moves into `unit`, and `S231:hasDisplayUnit` into `displayUnit`. The
//!   QUDT key is matched by its expanded IRI alone. (Bound to the S231 namespace, `qudt:hasUnit`
//!   is `S231:hasUnit` under another prefix, and is read as that.) `qudt:hasQuantityKind` is not
//!   read under any binding (decision 1: modelica-json's quantity table is lossy at
//!   `PressureDifference`).
//! - **A `hasUnit` key that reading does not reach is refused** (issue #675,
//!   [`super::unread_qudt_has_unit`]): `qudt:hasUnit` under a `qudt` prefix the document binds
//!   nowhere (`malformed-document`), and `hasUnit`, in any letter case, in a near miss of a QUDT
//!   schema namespace or in the QUDT unit vocabulary (`vocabulary-namespace-mismatch`; the letter
//!   case and a namespace path in another case with another edit since issue #830). Either would
//!   leave a declared unit unread. Under a prefix bound to an unrelated namespace the key is that
//!   vocabulary's property and stays in the pass-through map. A node with a `@context` of its own
//!   is refused for that scoped context alone.
//! - **Two spellings of one property on one node** — compact plus expanded, two expanded, or
//!   `S231:unit` beside `qudt:hasUnit` — are refused (`malformed-document`) rather than one being
//!   chosen, even when their values agree. A compact key the DTO cannot represent (an explicit
//!   `null` or `[]`) counts: it is read from the authored JSON.
//! - **A key written twice on one node**, in any spelling, never reaches this pass:
//!   [`crate::parse_document`] refuses a document that writes any member twice, at any depth
//!   (issues #898 and #899; a repeated compact modeled key is a `duplicate field` parse error).
//! - **Whitespace near misses** — a key that names a modeled property only after trimming
//!   surrounding whitespace (`"S231:min "`, `"qudt:hasUnit "`), or is a refused `hasUnit` key
//!   only then, since the trimmed key is matched like any other — are refused
//!   (`malformed-document`).
//! - A value that does not fit the modeled field's shape is refused (`malformed-document`), the
//!   resolver-side twin of the parse error the compact spelling raises.
//! - **A key one edit from a modeled property is refused** (issue #691,
//!   [`super::unread_modeled_key`]): any key carrying a CXF invisible character, a
//!   key that is a modeled key once letter case is ignored anywhere in its expansion, and a
//!   modeled name with no prefix that nothing reads (each `malformed-document`), and a modeled
//!   term in a near miss of the S231 namespace, its path in another letter case among the edits
//!   where another comes with it (`vocabulary-namespace-mismatch`, issue #830).
//! - **A malformed key** is refused (issue #830 item 3, owner rulings of 2026-12-01,
//!   [`super::malformed_key`]): every key with an empty prefix (`:unit`, `:note`, `::unit`), a
//!   doubled colon after `S231`, `qudt` or a bound prefix (`S231::unit`), and whitespace inside a
//!   key that is, without it, a modeled key or one of the near misses above (`S231: unit`,
//!   `S231 :unit`), each `malformed-document`.
//!
//! - **Spelling** (issue #858, [`property_spelling`]): non-ASCII local names in S231 and
//!   QUDT schema, punctuation, keyword look-alikes and malformed web authorities.
//!
//! Every other key — unmodeled ASCII `S231:` terms (the translation-software label among them), other
//! vocabularies, keys that do not expand — stays in the pass-through map unchanged. The Layer-A
//! DTO itself is never rewritten: `parse_document` and `write_document` stay lossless (RT-1), and
//! export always writes the compact spelling.

#[path = "property_spelling.rs"]
mod property_spelling;

use std::collections::{BTreeMap, BTreeSet};

use oce_diag::{DiagCode, Diagnostic};

use crate::authored_nodes::AuthoredGraph;
use crate::dto_read_objects;

use super::expansion_budget::{ExpansionBudget, Site};
use super::malformed_key::{self, ColonDefect, colon_defect, without_whitespace};
use super::token_expansion::{Expansion, Iri, PrefixTable, expand_token};
use super::unread_modeled_key::{
    self, NamespaceMiss, bare_modeled_name, case_near_miss, cased_has_unit_near_qudt,
    ends_in_cased_has_unit, may_miss_s231_namespace, s231_namespace_near_miss, unbound_prefix_case,
    whole_case_near_miss,
};
use super::unread_qudt_has_unit::{UnreadHasUnit, unread_has_unit};
use super::vocabulary_namespace::{FOREIGN_NAMESPACES, foreign_key};
use crate::authored_diagnostics::AuthoredDiagnostics;
use crate::dto::{CxfDocument, Node};
use crate::excerpt::{key_excerpt, quoted_key};
use crate::export::S231_CONTEXT_IRI;
use crate::unit_iri::QUDT_SCHEMA_NAMESPACES;
use property_spelling::LocalNames;

/// Every property term the [`Node`] DTO models as a typed field, i.e. every `S231:<term>` serde
/// rename. A unit test pins this list against the DTO in both directions.
pub(super) const MODELED_TERMS: [&str; 25] = [
    "hasInput",
    "hasOutput",
    "hasParameter",
    "hasConstant",
    "containsBlock",
    "hasInstance",
    "isConnectedTo",
    "isOfDataType",
    "label",
    "accessSpecifier",
    "value",
    "min",
    "max",
    "nominal",
    "unit",
    "quantity",
    "displayUnit",
    "isFinal",
    "isArray",
    "numberDimensions",
    "sizeOfDimensions",
    "hasFmuPath",
    "isConditionalComponent",
    "conditionalExpression",
    "isReplaceable",
];

/// The S231 terms that are a second spelling of a modeled term (issue #631): `(the term as
/// written, the modeled term it is read as)`. CXF-Core's connector and parameter shapes name
/// `hasUnit` and `hasDisplayUnit`, and modelica-json writes `S231:hasDisplayUnit`.
pub(super) const S231_SPELLINGS: [(&str, &str); 2] =
    [("hasUnit", "unit"), ("hasDisplayUnit", "displayUnit")];

/// The QUDT schema property read as the modeled term `unit` (issue #631): modelica-json writes a
/// declared unit as `qudt:hasUnit`. It is read in [`QUDT_SCHEMA_NAMESPACES`] only, and refused
/// where it would otherwise go unread ([`super::unread_qudt_has_unit`]).
pub(super) const QUDT_HAS_UNIT: &str = "hasUnit";

/// One pass-through key that names a modeled property: the authored key and the modeled term.
struct Alias {
    key: String,
    term: &'static str,
}

/// What the authored bytes say of `doc`'s nodes ([`AuthoredGraph`]), or `None` without them. The
/// DTO cannot show either of the two things this is read for: a compact key whose value it
/// dropped (`null`, `[]`), and the value of a key that names a modeled property as written (issue
/// #890). The value of every key [`names_modeled_property`] holds for is written down; every
/// other value is skipped by its syntax, and nothing is built for it. A key or member written
/// twice is not among them: the parse refused the document (issues #898 and #899).
fn authored_graph(raw: Option<&[u8]>, table: &PrefixTable) -> Option<AuthoredGraph> {
    AuthoredGraph::read(raw?, &|key| names_modeled_property(key, table))
}

/// Whether the parse holds `key` in a node's pass-through map and the key names a modeled
/// property against `table` ([`KeyExpansion::Own`]): every key the rewrite can move into a field,
/// so every such key has its value as written. A compact key is read into its field by the parse
/// and is not one.
fn names_modeled_property(key: &str, table: &PrefixTable) -> bool {
    !dto_read_objects::NODE_KEYS.contains(&key) && modeled_key(key, table).is_some()
}

/// The modeled destination of a key, without allocating its expanded IRI.
pub(super) fn modeled_key(key: &str, table: &PrefixTable) -> Option<&'static str> {
    match expand_key(key, table) {
        KeyExpansion::Own(term) => Some(term),
        _ => None,
    }
}

/// Move every non-compact spelling of a modeled property into its typed field, in place.
///
/// `raw` is the authored JSON. Each key moved into a field is read from it, as written
/// ([`rewrite`]); without it, a node with such a key is refused instead. A node that writes a key
/// twice is not seen here: [`crate::parse_document`] refused the document. Diagnostics are
/// appended in `@graph` order, then key order, so the refusal list is deterministic. A node with
/// any refusal keeps its pass-through map untouched; the caller returns the refusals before any
/// later stage reads the document.
pub(super) fn normalize(
    doc: &mut CxfDocument,
    table: &PrefixTable,
    raw: Option<&[u8]>,
    budget: &mut ExpansionBudget,
    diags: &mut AuthoredDiagnostics,
) {
    let authored = authored_graph(raw, table);
    let locals = LocalNames::new(table);
    for (index, node) in doc.graph.iter_mut().enumerate() {
        let start = diags.len();
        let subject = if node.id.is_empty() {
            format!("@graph[{index}]")
        } else {
            oce_diag::quoted_identifier(&node.id)
        };
        let keys = authored.as_ref().map_or(&[][..], |graph| graph.keys(index));
        let scope = KeyScope {
            locals: &locals,
            table,
            subject: &subject,
        };
        let aliases = scope.aliases_of(node, budget, diags);
        if budget.has_ended() {
            if !node.id.is_empty() {
                diags.remember_source(start, &node.id);
            }
            return;
        }
        if !aliases.is_empty() {
            let keys = AuthoredKeySet::of(keys);
            let written = |key: &str| authored.as_ref().and_then(|graph| graph.value(index, key));
            rewrite(
                node,
                &aliases,
                &subject,
                &mut |key| keys.contains(key),
                &written,
                diags,
            );
        }
        if !node.id.is_empty() {
            diags.remember_source(start, &node.id);
        }
    }
    // `AsWritten` reproduces the decoded number, not its lexical kind. Read the original
    // tokens only once every key has an unambiguous destination.
    if diags.is_empty()
        && let Some(bytes) = raw
        && let Err(error) =
            crate::integer_tokens::check(doc, bytes, false, |key| modeled_key(key, table))
    {
        diags.push(error);
    }
}

/// The keys one node was authored with, sorted once and then looked up by binary search (issue
/// #751). Each alias of a node asks whether the node was also authored with its compact key;
/// scanning the keys for each alias cost `aliases × keys` comparisons, and each alias costs the
/// document only a `@context` term and a key. Built only for a node with an alias, the set costs
/// `keys × log keys` comparisons to sort and `log keys` a lookup, and it keeps no unsorted copy
/// to scan. Looked up, never iterated, so the order of the sort reaches nothing.
struct AuthoredKeySet<'k> {
    sorted: Vec<&'k str>,
}

impl<'k> AuthoredKeySet<'k> {
    /// The keys `keys`, sorted.
    fn of(keys: &'k [String]) -> Self {
        let mut sorted: Vec<&str> = keys.iter().map(String::as_str).collect();
        sorted.sort_unstable_by(|a, b| compare_keys(a, b));
        Self { sorted }
    }

    /// Whether the node was authored with the key `key`.
    fn contains(&self, key: &str) -> bool {
        #[cfg(test)]
        KEY_LOOKUPS.with(|count| count.set(count.get() + 1));
        self.sorted
            .binary_search_by(|authored| compare_keys(authored, key))
            .is_ok()
    }
}

/// Compare two keys, counted in test builds (`key_comparisons_counted_by`).
fn compare_keys(a: &str, b: &str) -> std::cmp::Ordering {
    #[cfg(test)]
    KEY_COMPARISONS.with(|count| count.set(count.get() + 1));
    a.cmp(b)
}

#[cfg(test)]
thread_local! {
    /// The key comparisons [`AuthoredKeySet`] made on this thread, counted in test builds only.
    static KEY_COMPARISONS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The lookups [`AuthoredKeySet::contains`] answered on this thread, counted in test builds
    /// only.
    static KEY_LOOKUPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Run `run` and return how many key comparisons [`AuthoredKeySet`] made and how many lookups it
/// answered on this thread, with its result: counts, the same on every run and every host, never
/// elapsed time.
#[cfg(test)]
fn key_comparisons_counted_by<R>(run: impl FnOnce() -> R) -> (u64, u64, R) {
    KEY_COMPARISONS.with(|count| count.set(0));
    KEY_LOOKUPS.with(|count| count.set(0));
    let result = run();
    (
        KEY_COMPARISONS.with(std::cell::Cell::get),
        KEY_LOOKUPS.with(std::cell::Cell::get),
        result,
    )
}

/// The modeled term an expanded key `iri` names in the S231 vocabulary bound to `namespace`, if
/// any: the whole remainder after `namespace` is a modeled term, or a second spelling of one
/// ([`S231_SPELLINGS`]).
fn modeled_term(iri: Iri<'_>, namespace: &str) -> Option<&'static str> {
    let term = iri.strip_prefix(namespace)?;
    MODELED_TERMS
        .iter()
        .copied()
        .find(|modeled| term.is(modeled))
        .or_else(|| {
            S231_SPELLINGS
                .iter()
                .find(|(written, _)| term.is(written))
                .map(|(_, modeled)| *modeled)
        })
}

/// The modeled term an expanded key `iri` names in the QUDT schema, if any: `unit` for
/// [`QUDT_HAS_UNIT`] in either of [`QUDT_SCHEMA_NAMESPACES`], and nothing else.
fn qudt_term(iri: Iri<'_>) -> Option<&'static str> {
    QUDT_SCHEMA_NAMESPACES
        .iter()
        .filter_map(|namespace| iri.strip_prefix(namespace))
        .any(|term| term.is(QUDT_HAS_UNIT))
        .then_some("unit")
}

/// How a key expands against a document's prefix table, before any near miss is judged.
enum KeyExpansion<'k> {
    /// A modeled term in the S231 namespace, or `hasUnit` in a QUDT schema namespace.
    Own(&'static str),
    /// Any other key that expands: the expansion, and whether it is the key as written.
    Other(Iri<'k>, bool),
    /// A key with no expansion.
    Relative,
}

/// How `key` expands against `table`. The one place a key is found to name a modeled term:
/// [`KeyScope::meaning`] reads a key as [`KeyMeaning::Own`] only from here, and the scan of the
/// authored bytes writes down the value of every key this finds one for
/// ([`names_modeled_property`]), so a key the rewrite moves always has its value as written.
fn expand_key<'k>(key: &'k str, table: &'k PrefixTable) -> KeyExpansion<'k> {
    if let Some(term) = key
        .strip_prefix("S231:")
        .and_then(|t| modeled_term(Iri::whole(t), ""))
    {
        return KeyExpansion::Own(term);
    }
    let (iri, written) = match expand_token(key, table) {
        Expansion::Expanded(iri) => (iri, false),
        Expansion::Verbatim => (Iri::whole(key), true),
        Expansion::Relative => return KeyExpansion::Relative,
    };
    match modeled_term(iri, S231_CONTEXT_IRI).or_else(|| qudt_term(iri)) {
        Some(term) => KeyExpansion::Own(term),
        None => KeyExpansion::Other(iri, written),
    }
}

/// What a key means against one document: its prefix table, and the node being read (for
/// messages).
struct KeyScope<'a> {
    locals: &'a LocalNames<'a>,
    table: &'a PrefixTable,
    subject: &'a str,
}

/// How one pass-through key relates to the modeled properties.
enum KeyMeaning {
    /// A non-ASCII local name revealed by removing whitespace.
    NonAscii(char),
    Punctuation(&'static str),
    /// A modeled term in the S231 namespace, or `hasUnit` in a QUDT schema namespace.
    Own(&'static str),
    /// A modeled term in a foreign namespace.
    Foreign(&'static str, &'static str),
    /// `hasUnit` where the QUDT schema reading does not reach it: under an unbound `qudt`
    /// prefix, or in a near miss of a QUDT namespace.
    Unread(UnreadHasUnit),
    /// The key of a modeled property once letter case is ignored; holds that key.
    Case(String),
    /// A modeled name in a near miss of the S231 namespace.
    Namespace(NamespaceMiss),
    /// A key whose whole expansion is a modeled key's once letter case is ignored; holds that
    /// modeled key.
    Expansion(String),
    /// A modeled name, in any letter case, with no prefix, which nothing reads: no `@context`
    /// term of that name exists, or one binds some other IRI.
    Bare(&'static str),
    /// A key with an empty prefix, whatever follows it, or a doubled colon after a prefix the
    /// engine knows (issue #830, owner ruling of 2026-12-01).
    Colon(ColonDefect),
    /// A key that holds whitespace inside it and that, with all of its whitespace removed, is a
    /// modeled key or a refused near miss of one (issue #830): that key, and what it means.
    Spaced(String, Box<KeyMeaning>),
    /// A key whose expansion had to be joined to be judged and did not fit the document's
    /// expansion budget: refused there, and nothing else is said of it.
    Ended,
    /// Anything else.
    Unrelated,
}

impl KeyScope<'_> {
    /// Classify `key` (already trimmed by the caller when probing a near miss).
    ///
    /// The key's expansion is read in place ([`Iri`]): a key costs no copy and no reading of the
    /// IRI the `@context` binds, whatever it turns out to mean (GitHub issue #709). Two
    /// readings need the expansion whole: the near-miss check of a key that ends in `hasUnit`
    /// ([`unread_has_unit`]), and that of a key under the S231 host that ends in a modeled name
    /// ([`s231_namespace_near_miss`], issue #691). A key expanded through the `@context`, by a
    /// prefix or as a term, is joined for them once through `budget`, and one that does not fit
    /// is refused there and read as unrelated. A refusal names the node as the rest of this
    /// pass does, by its `@id` as written, where a slot's names it expanded: keys are read
    /// before any `@id` is.
    ///
    /// A key with no prefix that is a modeled name in any letter case, and that nothing else
    /// reads or refuses, is [`KeyMeaning::Bare`]: no `@context` term of that name binds a
    /// modeled property, and this engine reads no `@vocab`. Where a term of that name binds
    /// something else, the refusal names the binding (issue #830). A key that holds whitespace
    /// inside it and is something this reads or refuses once all of it is removed is
    /// [`KeyMeaning::Spaced`] (issue #830, [`super::malformed_key`]); the key is copied without
    /// its whitespace for that, and the copy read as any key is. A key whose expansion did not fit
    /// the budget is [`KeyMeaning::Ended`], refused there and nowhere else.
    ///
    /// Before any of that, a key with an empty prefix, whatever follows it, or with a doubled colon
    /// after `S231`, `qudt` or a prefix the `@context` binds is [`KeyMeaning::Colon`] (the owner's
    /// ruling of 2026-12-01, "refuse every one"): it is not expanded, so no `@context` term reads
    /// it.
    fn meaning(
        &self,
        key: &str,
        budget: &mut ExpansionBudget,
        diags: &mut AuthoredDiagnostics,
    ) -> KeyMeaning {
        if let Some(defect) = colon_defect(key, |prefix| self.table.contains_key(prefix)) {
            return KeyMeaning::Colon(defect);
        }
        match self.expanded_meaning(key, budget, diags) {
            KeyMeaning::Unrelated => {
                if let Some(name) = bare_modeled_name(key) {
                    return KeyMeaning::Bare(name);
                }
                let Some(compact) = without_whitespace(key) else {
                    return KeyMeaning::Unrelated;
                };
                if let Some(found) = self.locals.non_ascii(&compact, self.table) {
                    return KeyMeaning::NonAscii(found);
                }
                // The copy holds no whitespace, so this reads it once and goes no deeper.
                match self.meaning(&compact, budget, diags) {
                    KeyMeaning::Unrelated => KeyMeaning::Unrelated,
                    KeyMeaning::Ended => KeyMeaning::Ended,
                    inner => KeyMeaning::Spaced(compact, Box::new(inner)),
                }
            }
            meaning => meaning,
        }
    }

    /// What the key `key` is, read as `meaning`, for the message of a key that is `key` only once
    /// some of its whitespace is removed or trimmed; and the key to write, where one key is meant.
    fn described(&self, key: &str, meaning: &KeyMeaning) -> (String, Option<String>) {
        match meaning {
            KeyMeaning::NonAscii(found) => (
                format!("its local name contains \\u{{{:04X}}}", u32::from(*found)),
                None,
            ),
            KeyMeaning::Own(term) => (
                format!("it names the modeled term `{term}`"),
                Some(format!("S231:{term}")),
            ),
            KeyMeaning::Foreign(term, namespace) => (
                format!(
                    "it names the modeled term `{term}` in `{namespace}`, where the S231 \
                     vocabulary is not read"
                ),
                Some(format!("S231:{term}")),
            ),
            KeyMeaning::Unread(unread) => (unread.described(), None),
            KeyMeaning::Case(modeled) => (
                format!("it differs only in letter case from `{modeled}`"),
                Some(modeled.clone()),
            ),
            KeyMeaning::Namespace(miss) => (
                format!("it {}", miss.described()),
                Some(format!("S231:{}", miss.name)),
            ),
            KeyMeaning::Expansion(modeled) => (
                format!("its expansion differs only in letter case from that of `{modeled}`"),
                Some(modeled.clone()),
            ),
            KeyMeaning::Bare(name) => {
                let binding = self.binding(key);
                let write = binding.is_none().then(|| format!("S231:{name}"));
                (unread_modeled_key::bare_described(name, binding), write)
            }
            KeyMeaning::Colon(defect) => (defect.described(key), defect.write()),
            KeyMeaning::Punctuation(name) => (
                format!("it adds punctuation to the modeled property `{name}`"),
                Some(format!("S231:{name}")),
            ),
            KeyMeaning::Spaced(compact, inner) => {
                let (inner, write) = self.described(compact, inner);
                (
                    format!("it holds whitespace inside it too, and without that, {inner}"),
                    write,
                )
            }
            // Never asked: neither is a key any rule refuses.
            KeyMeaning::Ended | KeyMeaning::Unrelated => {
                ("it is read as no modeled property".to_owned(), None)
            }
        }
    }

    /// What the `@context` term named `key` binds, where one is: asked only to word the refusal
    /// of a bare modeled name ([`KeyMeaning::Bare`]) and of a key with whitespace inside it that
    /// is itself a term ([`KeyMeaning::Spaced`]), while the list has room for it.
    fn binding(&self, key: &str) -> Option<&str> {
        self.table.get(key).map(String::as_str)
    }

    /// [`Self::meaning`] of `key` by its expansion alone.
    fn expanded_meaning(
        &self,
        key: &str,
        budget: &mut ExpansionBudget,
        diags: &mut AuthoredDiagnostics,
    ) -> KeyMeaning {
        let (iri, written) = match expand_key(key, self.table) {
            KeyExpansion::Own(term) => return KeyMeaning::Own(term),
            KeyExpansion::Other(iri, written) => (iri, written),
            // A key with no expansion is no property. One that is a modeled key under an
            // unbound prefix that is no scheme (a long s for the `S`) is refused.
            KeyExpansion::Relative => {
                return unbound_prefix_case(key).map_or_else(
                    || {
                        self.locals
                            .spelling_miss(key, Iri::whole(key), true, self.table)
                    },
                    KeyMeaning::Case,
                );
            }
        };
        if let Some(modeled) = case_near_miss(key, iri, written) {
            return KeyMeaning::Case(modeled);
        }
        if let Some(foreign) = FOREIGN_NAMESPACES
            .iter()
            .find_map(|ns| modeled_term(iri, ns).map(|term| KeyMeaning::Foreign(term, ns)))
        {
            return foreign;
        }
        // A long punctuation run can be part of a shared binding. Recognize it on
        // the borrowed pieces before an ending such as `unit` triggers a join.
        let spelling = self.locals.spelling_miss(key, iri, written, self.table);
        if !matches!(spelling, KeyMeaning::Unrelated) {
            return spelling;
        }
        // Only a key that ends in `hasUnit` can be an unread one, and only one under the S231
        // host that ends in a modeled name a near miss of that namespace; both are judged on
        // the pieces, which spares every other key the join.
        let has_unit = iri.ends_with(QUDT_HAS_UNIT);
        let cased_unit = ends_in_cased_has_unit(iri);
        let s231 = may_miss_s231_namespace(iri);
        if has_unit || cased_unit || s231 {
            // The checks read the whole expansion, bound IRI included. A key that is the IRI is
            // read as the document wrote it, once; any other is joined through `budget`, so the
            // keys of a document cannot have a bound IRI read more than the budget and
            // themselves.
            let joined;
            let whole = if written {
                key
            } else {
                let site = Site {
                    slot: "property key",
                    reference: false,
                    node: Some(self.subject),
                };
                let Some(expansion) = budget.expand(iri, key, site, diags) else {
                    return KeyMeaning::Ended;
                };
                joined = expansion;
                &joined
            };
            if s231 && let Some(miss) = s231_namespace_near_miss(whole) {
                return KeyMeaning::Namespace(miss);
            }
            if has_unit && let Some(unread) = unread_has_unit(whole) {
                return KeyMeaning::Unread(unread);
            }
            if cased_unit && let Some(written) = cased_has_unit_near_qudt(whole) {
                return KeyMeaning::Unread(UnreadHasUnit::Namespace(written));
            }
        }
        // What no namespace rule refused may still be a modeled key in another letter case
        // anywhere in its expansion: the namespace's path among them.
        whole_case_near_miss(iri).map_or(KeyMeaning::Unrelated, KeyMeaning::Expansion)
    }

    /// Collect the pass-through keys of `node` that name a modeled property, in the S231
    /// namespace or as the QUDT schema's `hasUnit`, refusing foreign-namespace and whitespace
    /// near-miss spellings and a `hasUnit` key that would go unread. On a node that carries a
    /// `@context` of its own, which is refused as a scoped context, an unread `hasUnit` key is
    /// not refused as well: the document-level bindings are not what that node meant its keys by.
    ///
    /// Stops at the first key whose expansion does not fit `budget`, which is refused there.
    fn aliases_of(
        &self,
        node: &Node,
        budget: &mut ExpansionBudget,
        diags: &mut AuthoredDiagnostics,
    ) -> Vec<Alias> {
        let subject = self.subject;
        let scoped = node.other.contains_key("@context");
        let mut aliases = Vec::new();
        for key in node.other.keys() {
            if budget.has_ended() {
                break;
            }
            let trimmed = key.trim();
            let invisible_key = |found| {
                // A spelling such as `urn:x` can be a full IRI or expand through a
                // declared prefix. Use the same decision as property lookup.
                let shown = match expand_token(trimmed, self.table) {
                    Expansion::Verbatim => oce_diag::quoted_identifier(key),
                    _ => quoted_key(key),
                };
                unread_modeled_key::invisible_refusal(&shown, found, subject)
            };
            // An invisible character inside the key is refused before anything else is asked of
            // it (issue #691): the key escapes every other check, in any namespace.
            if let Some(found) = unread_modeled_key::invisible(trimmed) {
                diags.raise(|| invisible_key(found));
                continue;
            }
            if !scoped && let Some(found) = self.locals.non_ascii(trimmed, self.table) {
                diags.raise(|| malformed_key::non_ascii_refusal(key, found, subject));
                continue;
            }
            if !scoped && let Some(name) = property_spelling::wrapped(trimmed, self.table) {
                diags.raise(|| malformed_key::punctuation_refusal(key, name, subject));
                continue;
            }
            if key.starts_with('@') {
                if let Some(found) = unread_modeled_key::invisible(key) {
                    diags.raise(|| invisible_key(found));
                }
                continue;
            }
            if trimmed != key {
                let refused = match self.meaning(trimmed, budget, diags) {
                    KeyMeaning::NonAscii(found) => {
                        if !scoped {
                            diags.raise(|| malformed_key::non_ascii_refusal(key, found, subject));
                        }
                        true
                    }
                    KeyMeaning::Own(term) | KeyMeaning::Foreign(term, _) => {
                        diags.raise(|| {
                            malformed(
                                subject,
                                format!(
                                    "property key {:?} on node `{subject}` carries surrounding \
                                     whitespace; without it, it names the modeled term `{term}`; \
                                     write it as `S231:{term}`",
                                    key_excerpt(key)
                                ),
                            )
                        });
                        true
                    }
                    KeyMeaning::Unread(unread) if !scoped => {
                        diags.raise(|| unread.whitespace_refusal(key, subject));
                        true
                    }
                    KeyMeaning::Case(modeled) if !scoped => {
                        let without = format!("it differs only in letter case from `{modeled}`");
                        diags.raise(|| {
                            unread_modeled_key::whitespace_refusal(key, &without, subject)
                        });
                        true
                    }
                    KeyMeaning::Namespace(miss) if !scoped => {
                        let without = format!("it {}", miss.described());
                        diags.raise(|| {
                            unread_modeled_key::whitespace_refusal(key, &without, subject)
                        });
                        true
                    }
                    KeyMeaning::Expansion(modeled) if !scoped => {
                        let without = format!(
                            "its expansion differs only in letter case from that of `{modeled}`"
                        );
                        diags.raise(|| {
                            unread_modeled_key::whitespace_refusal(key, &without, subject)
                        });
                        true
                    }
                    KeyMeaning::Bare(name) if !scoped => {
                        diags.raise(|| {
                            let binding = self.binding(trimmed);
                            let without = unread_modeled_key::bare_described(name, binding);
                            unread_modeled_key::whitespace_refusal(key, &without, subject)
                        });
                        true
                    }
                    meaning @ (KeyMeaning::Colon(_)
                    | KeyMeaning::Punctuation(_)
                    | KeyMeaning::Spaced(..))
                        if !scoped =>
                    {
                        diags.raise(|| {
                            let (without, _) = self.described(trimmed, &meaning);
                            unread_modeled_key::whitespace_refusal(key, &without, subject)
                        });
                        true
                    }
                    // Not judged on a node with a `@context` of its own, which is refused; and a
                    // key whose expansion did not fit is refused for that alone.
                    KeyMeaning::Unread(_)
                    | KeyMeaning::Case(_)
                    | KeyMeaning::Namespace(_)
                    | KeyMeaning::Expansion(_)
                    | KeyMeaning::Bare(_)
                    | KeyMeaning::Colon(_)
                    | KeyMeaning::Punctuation(_)
                    | KeyMeaning::Spaced(..)
                    | KeyMeaning::Ended => true,
                    KeyMeaning::Unrelated => false,
                };
                // What is left is whitespace around a key no rule reads; where it is a control
                // character too (a tab, a line break), the key carries one.
                if !refused && let Some(found) = unread_modeled_key::invisible(key) {
                    diags.raise(|| invisible_key(found));
                }
                continue;
            }
            match self.meaning(key, budget, diags) {
                KeyMeaning::NonAscii(found) => {
                    if !scoped {
                        diags.raise(|| malformed_key::non_ascii_refusal(key, found, subject));
                    }
                }
                KeyMeaning::Own(term) => aliases.push(Alias {
                    key: key.to_owned(),
                    term,
                }),
                KeyMeaning::Foreign(term, namespace) => {
                    diags.raise(|| foreign_key(key, subject, term, namespace));
                }
                KeyMeaning::Unread(unread) if !scoped => {
                    diags.raise(|| unread.refusal(key, subject));
                }
                KeyMeaning::Case(modeled) if !scoped => {
                    diags.raise(|| unread_modeled_key::case_refusal(key, &modeled, subject));
                }
                KeyMeaning::Namespace(miss) if !scoped => {
                    diags.raise(|| miss.refusal(key, subject));
                }
                KeyMeaning::Expansion(modeled) if !scoped => {
                    diags.raise(|| {
                        unread_modeled_key::expansion_case_refusal(key, &modeled, subject)
                    });
                }
                KeyMeaning::Bare(name) if !scoped => {
                    diags.raise(|| {
                        let binding = self.binding(key);
                        unread_modeled_key::bare_refusal(key, name, binding, subject)
                    });
                }
                KeyMeaning::Colon(defect) if !scoped => {
                    diags.raise(|| malformed_key::colon_refusal(key, &defect, subject));
                }
                KeyMeaning::Punctuation(name) if !scoped => {
                    diags.raise(|| malformed_key::punctuation_refusal(key, name, subject));
                }
                KeyMeaning::Spaced(compact, inner) if !scoped => {
                    diags.raise(|| {
                        let (without, write) = self.described(&compact, &inner);
                        malformed_key::inner_whitespace_refusal(
                            key,
                            &without,
                            write.as_deref(),
                            self.binding(key),
                            matches!(*inner, KeyMeaning::Colon(_)),
                            subject,
                        )
                    });
                }
                KeyMeaning::Unread(_)
                | KeyMeaning::Case(_)
                | KeyMeaning::Namespace(_)
                | KeyMeaning::Expansion(_)
                | KeyMeaning::Bare(_)
                | KeyMeaning::Colon(_)
                | KeyMeaning::Punctuation(_)
                | KeyMeaning::Spaced(..)
                | KeyMeaning::Ended
                | KeyMeaning::Unrelated => {}
            }
        }
        aliases
    }
}

/// Move each alias's value to the field its compact key names, read by the parse's own reader
/// from the value as the document wrote it.
///
/// `written` gives an alias's value as written ([`AuthoredGraph::value`]): every token in the
/// order the document wrote it. The aliases' values are read as the node
/// `{"S231:<term>": <value as written>, …}`, compact keys in key order, by
/// `serde_json::from_str::<Node>`, the reader [`crate::parse_document`] reads a node by. So each
/// value meets the field reader the compact spelling's value meets, token for token, at every
/// depth, and is read or refused as the compact spelling's is (issue #890). A value the reader
/// refuses is refused here as `malformed-document`, naming the aliased keys and quoting the
/// reader's message without its line and column (they are positions in that node, not in the
/// document): the resolver-side twin of the parse error the compact spelling raises. Before issue
/// #890 the value was read from its canonical text ([`crate::JsonText`]), which then kept the last
/// of a repeated member, so a value that repeated one loaded here where the compact spelling's was
/// refused. Since issues #898 and #899 no value written twice reaches this pass: the parse refuses
/// a document that writes any member twice, under any key.
///
/// Refuses a second spelling of one property; `explicit` reports whether the node was authored
/// with a key the DTO dropped (`null`, `[]`). An alias with no value as written (a document read
/// without its authored bytes) is refused: no other text of it is what the document wrote.
///
/// Only the aliases' own values are read: the node's modeled fields and its other keys no field
/// models are neither written nor read again (issue #875; the whole node was, which held every
/// value on it parsed twice over). An aliased value costs the rewrite its text as written while
/// the node is read, and the field the reader builds of it; no `serde_json::Value` is built (one
/// cost a map node of 632 bytes an object in it until issue #890). A node the rewrite refuses is
/// left as it was.
///
/// The node's other fields are left as read, with one change a re-read of the whole node also
/// made: an edge the node wrote as `[]`, which a write drops, is `OneOrMany::None`. The whole
/// re-read made one more, which this does not (GitHub #882): a `unit`, `quantity` or
/// `displayUnit` whose `@value`, `@type` or `@id` is written twice, re-read from what the node
/// writes, where each member is there once, became a typed literal or an IRI node and loaded.
/// Such a term is now refused by the parse (issues #898 and #899).
fn rewrite<'w>(
    node: &mut Node,
    aliases: &[Alias],
    subject: &str,
    explicit: &mut dyn FnMut(&str) -> bool,
    written: &dyn Fn(&str) -> Option<&'w str>,
    diags: &mut AuthoredDiagnostics,
) {
    let Some(mut read) = reread(node, aliases, subject, explicit, written, diags) else {
        return;
    };
    dto_read_objects::drop_empty_edges(node);
    for alias in aliases {
        dto_read_objects::move_field(&mut read, node, &format!("S231:{}", alias.term));
    }
    let renamed: BTreeSet<&str> = aliases.iter().map(|alias| alias.key.as_str()).collect();
    node.other.retain_keys(|key| !renamed.contains(key));
}

/// The aliases' values of `node` read as a node that writes each, as written, under its compact
/// key and nothing else, or `None` with the refusal raised.
fn reread<'w>(
    node: &Node,
    aliases: &[Alias],
    subject: &str,
    explicit: &mut dyn FnMut(&str) -> bool,
    written: &dyn Fn(&str) -> Option<&'w str>,
    diags: &mut AuthoredDiagnostics,
) -> Option<Node> {
    let mut claimed: BTreeMap<&str, &str> = BTreeMap::new();
    let mut duplicate = false;
    for alias in aliases {
        let compact = format!("S231:{}", alias.term);
        let first = if dto_read_objects::writes_field(node, &compact) || explicit(&compact) {
            Some(compact.as_str())
        } else {
            claimed.get(alias.term).copied()
        };
        if let Some(first) = first {
            duplicate = true;
            diags.raise(|| {
                malformed(
                    subject,
                    [
                        "node `",
                        subject,
                        "` writes `S231:",
                        alias.term,
                        "` twice, as `",
                        &quoted_key(first),
                        "` and as `",
                        &quoted_key(&alias.key),
                        "`; a property must have exactly one spelling",
                    ]
                    .concat(),
                )
            });
            continue;
        }
        claimed.insert(alias.term, &alias.key);
    }
    if duplicate {
        return None;
    }
    // Each term is here once, so each compact key is written once, in key order.
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    for alias in aliases {
        let Some(value) = written(&alias.key) else {
            diags.push(malformed(
                subject,
                format!("node `{subject}` could not be re-read to normalize its property keys"),
            ));
            return None;
        };
        values.insert(alias.term, value);
    }
    let length: usize = values
        .iter()
        .map(|(term, value)| term.len() + value.len() + 9)
        .sum();
    let mut object = String::with_capacity(length + 2);
    object.push('{');
    for (index, (term, value)) in values.iter().enumerate() {
        if index > 0 {
            object.push(',');
        }
        // A modeled term is a plain identifier, so its key needs no escape.
        object.push_str("\"S231:");
        object.push_str(term);
        object.push_str("\":");
        object.push_str(value);
    }
    object.push('}');
    match serde_json::from_str::<Node>(&object) {
        Ok(read) => Some(read),
        Err(error) => {
            let keys: Vec<_> = aliases.iter().map(|alias| quoted_key(&alias.key)).collect();
            diags.push(malformed(
                subject,
                format!(
                    "node `{subject}` carries a modeled property written as `{}` whose value does \
                     not fit the modeled field: {}",
                    keys.join("`, `"),
                    reader_message(&error)
                ),
            ));
            None
        }
    }
}

/// The reader's message for `error`, without the line and column `serde_json` adds to an error
/// read from text: those are positions in the node [`reread`] reads, not in the document.
fn reader_message(error: &serde_json::Error) -> String {
    let message = error.to_string();
    let position = format!(" at line {} column {}", error.line(), error.column());
    let detail = message.strip_suffix(&position).unwrap_or(&message);
    // The decoder supplies a Debug-rendered string here, not its source span. Bound that
    // opaque detail; leave fixed shape errors and already-quoted repeated keys intact.
    for prefix in ["invalid type: string \"", "invalid value: string \""] {
        if let Some((written, expected)) = detail
            .strip_prefix(prefix)
            .and_then(|rest| rest.rsplit_once("\", expected "))
        {
            return format!(
                "{prefix}{}\", expected {expected}",
                crate::excerpt::quoted(written)
            );
        }
    }
    detail.to_owned()
}

/// A `malformed-document` refusal about `subject`.
fn malformed(subject: &str, message: String) -> Diagnostic {
    Diagnostic::error(DiagCode::MalformedDocument, message).with_subject(subject)
}

#[cfg(test)]
#[path = "property_keys_cost_tests.rs"]
mod cost_tests;

#[cfg(test)]
#[path = "property_keys_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "property_keys_repeated_member_tests.rs"]
mod repeated_member_tests;
