//! A term bound to two different IRIs across the maps of a `@context` list: refused, never read as
//! the later binding (issue #902; owner ruling of 2026-12-04).
//!
//! JSON-LD 1.1 processes a list of contexts in order, and a term a later map defines again
//! replaces the earlier definition. So `[{"lo": "…S231#max"}, {"lo": "…S231#min"}]` read a port's
//! `"lo": 5.0` as its `min`, and with the two maps swapped as its `max`: the same silent override
//! as a term bound twice in one map (issue #898), which the parse refuses. The engine already
//! refuses other legal JSON-LD outside its subset (`@base`, `@vocab`, remote and scoped contexts),
//! so a term bound in a later map to an IRI other than the one in force is refused as
//! `non-subset-construct`, one diagnostic per term. A term bound again to the same IRI changes
//! nothing and is accepted.
//!
//! **What "the same IRI" is.** A binding this reader accepts is an absolute IRI taken as written,
//! after JSON unescaping ([`super::merge_context_entries`]); a token read through the term means
//! that text, never re-expanded. So two bindings are the same IRI when their text is equal byte
//! for byte, which is how JSON-LD 1.1 compares IRI mappings: no case folding (`HTTP://` and
//! `http://` differ), no percent-decoding, no Unicode normalization, while `"\u0078"` and `"x"`
//! are one. The forms a binding cannot take are refused by the rules that already own them, and
//! never reach this comparison:
//!
//! - a compact IRI through a prefix bound in the context (`"t": "ex:x"` with `ex` bound) is a
//!   nested compact IRI, refused as `non-subset-construct` whatever it expands to; a compact form
//!   whose prefix is bound nowhere is an absolute IRI of that scheme and compares as written;
//! - `null`, JSON-LD's way to remove a term, and every other value that is no string, are refused
//!   as `malformed-document`;
//! - a relative value, a term or IRI holding an invisible character, the empty term, the term `_`
//!   and an IRI-shaped term that does not bind its own expansion keep their own refusals;
//! - a keyword (`@version`, `@protected`, …) or a key of keyword form is skipped, and `@base`,
//!   `@import` and `@vocab` are refused in every map they appear in;
//! - a list inside a list is no inline map, and is refused as `malformed-document`.
//!
//! Only bindings that were accepted are compared: a refused binding never became one. A term whose
//! later binding is refused for its form is refused for that, not as rebound.
//!
//! **Beside the rule for a moved prefix.** A term spelled as a compact IRI must bind its own
//! expansion under the whole context ([`super::rebound_term_refusals`]). When a later map binds its
//! prefix to a different IRI, both rules hold: the prefix is refused here and the term there, each
//! diagnostic naming its own term. When a later map binds the prefix for the first time, nothing is
//! rebound, and that rule alone refuses the term.
//!
//! **Bounded.** One ordered-map lookup per accepted binding, and one copy of each term's name while
//! the context is read; the IRIs are compared in place. A diagnostic quotes the term in at most 512
//! bytes before escaping invisible characters, names the two entries by position, and quotes no
//! IRI. They are raised in term order once the whole list is read, each only while the refusal list
//! has room, so no hash order reaches the output and a document sets neither the size of a
//! diagnostic nor the work of building one the list has no room for.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::authored_diagnostics::AuthoredDiagnostics;
use crate::key::Key;
use crate::work;
use oce_diag::quoted_identifier;
use oce_diag::{DiagCode, Diagnostic};

use super::token_expansion::PrefixTable;

/// A term as the maps below hold it, owned; one borrowed from the document looks it up.
type Term<'t> = Key<Cow<'t, str>>;

/// The bindings of a `@context` list as its maps are merged in order: which entry first bound each
/// term to the IRI in force, and the terms a later entry bound to a different one.
#[derive(Debug, Default)]
pub(super) struct ListBindings {
    /// The entry of the list that first bound each term to its IRI in force.
    first: BTreeMap<Term<'static>, usize>,
    /// Each term a later entry bound to a different IRI: the entry of its first binding and that
    /// of the first later binding that differs from it.
    rebound: BTreeMap<Term<'static>, (usize, usize)>,
}

impl ListBindings {
    /// Bind `term` to `iri` in `table`, as the map at position `entry` of the list does. A term the
    /// table already binds to a different IRI is recorded as rebound (once, however many maps
    /// rebind it); the later binding still replaces the earlier one in `table`, so every other rule
    /// reads the context as JSON-LD merges it.
    pub(super) fn bind(&mut self, table: &mut PrefixTable, term: &str, iri: &str, entry: usize) {
        let key = Term::new(Cow::Borrowed(term));
        let owned = || Term::new(Cow::Owned(term.to_owned()));
        work::read_text(term);
        match table.get_mut(term) {
            Some(held) if held.as_str() == iri => {}
            Some(held) => {
                work::read_text(term);
                if !self.rebound.contains_key(&key) {
                    work::read_text(term);
                    let first = self.first.get(&key).copied().unwrap_or(entry);
                    self.rebound.insert(owned(), (first, entry));
                }
                iri.clone_into(held);
            }
            None => {
                work::read_text(term);
                self.first.insert(owned(), entry);
                table.insert(term.to_owned(), iri.to_owned());
            }
        }
    }

    /// Raise the refusal of each rebound term into `diags`, in term order.
    pub(super) fn refuse(&self, diags: &mut AuthoredDiagnostics) {
        for (term, &(first, later)) in &self.rebound {
            let term = term.value();
            diags.raise_on(term, || rebound_refusal(term, first, later));
        }
    }
}

/// The refusal of `term`, bound in entry `first` of the `@context` list and to a different IRI in
/// entry `later`: `non-subset-construct`, subject the term quoted as the message quotes it.
fn rebound_refusal(term: &str, first: usize, later: usize) -> Diagnostic {
    work::steps(1);
    let quoted = quoted_identifier(term);
    Diagnostic::error(
        DiagCode::NonSubsetConstruct,
        format!(
            "@context term `{quoted}` is bound in entry {first} of the `@context` list and to a \
             different IRI in entry {later}; JSON-LD 1.1 lets the later map replace the binding, \
             which this engine does not read, because the last map of the list would then decide \
             what the term means; bind the term in one map, or to the same IRI in each"
        ),
    )
    .with_subject(quoted)
}

#[cfg(test)]
#[path = "context_list_rebinding_tests.rs"]
mod tests;
