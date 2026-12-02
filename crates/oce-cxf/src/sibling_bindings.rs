//! A leaf instance's parameter table, read as the sibling scope of its later members.
//!
//! Step 7 grounds a leaf's members in declaration order, and each later member's expression may
//! read an earlier one by name. Every binding the sibling scope holds is also a row of the
//! instance's parameter table, the same name and the same value in the same order: the scalar
//! path and every minted array element push both together. So the scope here **is** the table,
//! with a name index over it, instead of a second copy beside it.
//!
//! What a row costs on top of the table's own `(Arc<str>, Value)` (issue #864): a 4-byte slot of
//! the name index, kept at most half full, and an 8-byte cell that holds the row's
//! [`EvalResult`] once an expression reads it. A copy of every binding as an `EvalResult`
//! (56 bytes), a second slot for it and a `HashMap` entry for its name, as the scope held before,
//! cost a written array element about 147 bytes at the reader's peak; this costs it about 16.
//! A row an expression reads costs its `EvalResult` once, however often it is read, and only
//! expressions read rows, so what they materialize is bounded by the names the document's
//! expressions spell.
//!
//! Name resolution is the [`IndexedEntries`](crate::scope_chain::IndexedEntries) rule: the
//! latest row of a name wins. The index is lookup-only, never iterated, so its slot order never
//! reaches a model id or a vector order; its hash keys are random per instance, as a std
//! `HashMap`'s are, so a document cannot choose names that collide. Total and panic-free.

use std::cell::OnceCell;
use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;

use oce_expr::EvalResult;
use oce_model::Value;

use crate::scope_chain::Bindings;

/// An index slot that holds no row.
const EMPTY: u32 = u32::MAX;

/// An open-addressing index from a name to the position of its latest row, the rows' names read
/// from the table it indexes. Linear probing over a slot array at most half full.
#[derive(Debug, Default)]
struct NameIndex {
    /// Each slot holds a row position, or [`EMPTY`].
    slots: Vec<u32>,
    /// The occupied slots: the distinct names indexed.
    names: usize,
    /// The hash keys, random per index.
    keys: RandomState,
}

impl NameIndex {
    /// The slot holding `name`'s row, or the empty slot where it would go; `None` only while the
    /// index has no slots.
    fn probe(&self, rows: &[(Arc<str>, Value)], name: &str) -> Option<(usize, bool)> {
        let len = self.slots.len();
        if len == 0 {
            return None;
        }
        // The remainder is below `len`, a `usize`, so it converts back losslessly.
        let mut at = (self.keys.hash_one(name) % len as u64) as usize;
        // The index is never full (at most half), so the probe meets an empty slot.
        for _ in 0..len {
            let slot = self.slots[at];
            if slot == EMPTY {
                return Some((at, false));
            }
            if rows
                .get(slot as usize)
                .is_some_and(|(row, _)| &**row == name)
            {
                return Some((at, true));
            }
            at = if at + 1 == len { 0 } else { at + 1 };
        }
        None
    }

    /// Make room for `more` names beside those indexed, rebuilding the slots from `rows` when the
    /// index would pass half full. Grows to at least twice its slots, so pushing one name at a
    /// time costs amortized constant work.
    fn reserve(&mut self, rows: &[(Arc<str>, Value)], more: usize) {
        let needed = self.names.saturating_add(more).saturating_mul(2);
        if needed <= self.slots.len() {
            return;
        }
        let len = needed.max(self.slots.len().saturating_mul(2)).max(8);
        let old = std::mem::replace(&mut self.slots, vec![EMPTY; len]);
        for slot in old.into_iter().filter(|&slot| slot != EMPTY) {
            if let Some((name, _)) = rows.get(slot as usize)
                && let Some((at, _)) = self.probe(rows, name)
            {
                self.slots[at] = slot;
            }
        }
    }

    /// Index row `position` of `rows` under its name, replacing an earlier row of the name.
    fn insert(&mut self, rows: &[(Arc<str>, Value)], position: u32) {
        let Some((name, _)) = rows.get(position as usize) else {
            return;
        };
        self.reserve(rows, 1);
        if let Some((at, found)) = self.probe(rows, name) {
            self.slots[at] = position;
            if !found {
                self.names += 1;
            }
        }
    }

    /// The position of `name`'s latest row.
    fn get(&self, rows: &[(Arc<str>, Value)], name: &str) -> Option<usize> {
        match self.probe(rows, name)? {
            (at, true) => Some(self.slots[at] as usize),
            (_, false) => None,
        }
    }
}

/// A leaf instance's parameter table under construction, and the sibling scope its later members
/// read: the latest row of a name is its binding.
#[derive(Debug, Default)]
pub(crate) struct SiblingBindings {
    /// The table, in push order: what [`SiblingBindings::into_table`] returns.
    rows: Vec<(Arc<str>, Value)>,
    /// Each row's value as a scope binding, made when an expression first reads it.
    read: Vec<OnceCell<Box<EvalResult>>>,
    /// The latest row of each name, for rows whose position fits a `u32`.
    index: NameIndex,
    /// Whether a row was pushed at a position the index cannot hold (`u32::MAX`, its empty slot,
    /// or past it). The resolver cannot reach it: an instance's rows are its scalar listings,
    /// each an element of its `hasParameter`, `hasConstant` or `hasInstance` list (every such list
    /// of the document held to [`crate::MAX_DOCUMENT_LIST_ELEMENTS`], 2^20, before the parse), and
    /// its array elements, held to the document's array element budget, the same 2^20. So a table
    /// holds at most 2^21 rows, three orders of magnitude below `u32::MAX`. The flag keeps the type total on its own: when
    /// it is set a lookup scans the rows from the latest, the same latest-wins answer, slower
    /// (`sibling_bindings_tests.rs` drives that path directly).
    unindexed: bool,
}

impl SiblingBindings {
    /// Make room for `more` rows, so a written array's rows are allocated once, at their size,
    /// instead of by doubling.
    pub(crate) fn reserve(&mut self, more: usize) {
        self.rows.reserve(more);
        self.read.reserve(more);
        self.index.reserve(&self.rows, more);
    }

    /// Append the row `(name, value)`; it is the binding of `name` from now on.
    pub(crate) fn push(&mut self, name: Arc<str>, value: Value) {
        let position = self.rows.len();
        self.rows.push((name, value));
        self.read.push(OnceCell::new());
        match u32::try_from(position) {
            Ok(position) if position != EMPTY => self.index.insert(&self.rows, position),
            _ => self.unindexed = true,
        }
    }

    /// An empty table whose lookups take the scan the index stands in for, as if a row had been
    /// pushed past the positions the index holds: for testing that path, which the resolver's
    /// budgets keep it from reaching.
    #[cfg(test)]
    pub(crate) fn unindexed() -> Self {
        Self {
            unindexed: true,
            ..Self::default()
        }
    }

    /// The table, rows in push order.
    pub(crate) fn into_table(self) -> Vec<(Arc<str>, Value)> {
        self.rows
    }

    /// The position of `name`'s latest row.
    fn position(&self, name: &str) -> Option<usize> {
        if self.unindexed {
            return self.rows.iter().rposition(|(row, _)| &**row == name);
        }
        self.index.get(&self.rows, name)
    }
}

impl Bindings for SiblingBindings {
    fn lookup(&self, name: &str) -> Option<&EvalResult> {
        let position = self.position(name)?;
        let (_, value) = self.rows.get(position)?;
        let cell = self.read.get(position)?;
        Some(cell.get_or_init(|| Box::new(EvalResult::Scalar(value.clone()))))
    }
}

#[cfg(test)]
#[path = "sibling_bindings_tests.rs"]
mod tests;
