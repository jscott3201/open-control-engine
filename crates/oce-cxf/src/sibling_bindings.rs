//! A leaf instance's parameter table, read as the sibling scope of its later members.
//!
//! Step 7 grounds a leaf's members in declaration order, and each later member's expression may
//! read an earlier one by name. Every binding the sibling scope holds is also a row of the
//! instance's parameter table, the same name and the same value in the same order: the scalar
//! path and every minted array element push both together. So the scope here **is** the table,
//! with a name index over it, instead of a second copy beside it.
//!
//! What a row costs on top of the table's own `(Arc<str>, Value)` (issue #864): a 4-byte slot of
//! the name index, kept at most half full, and a directory entry per 64 rows. A page of
//! binding cells is made only on a read in that page. A copy of every binding as an `EvalResult`
//! (56 bytes), a second slot for it and a `HashMap` entry for its name, as the scope held before,
//! cost a written array element about 147 bytes at the reader's peak.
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

type Row = (Arc<str>, Value);
const ROW_PAGE: usize = 1024;
const READ_PAGE: usize = 64;
type ReadPage = OnceCell<Box<[OnceCell<Box<EvalResult>>; READ_PAGE]>>;

/// Keep the common case (a small table, or one large written array) contiguous. Once a
/// large run fills the first allocation, a trailing member must not double it: that would
/// temporarily hold three copies of its space. Grow in fixed pages until the final handoff.
#[derive(Debug, Default)]
pub(crate) struct Rows {
    first: Vec<Row>,
    tail: Vec<Vec<Row>>,
    len: usize,
}

impl Rows {
    fn reserve(&mut self, more: usize) {
        if self.tail.is_empty() && self.first.len() < ROW_PAGE {
            self.first.reserve(more);
        }
    }

    fn push(&mut self, row: Row) {
        self.len += 1;
        if self.first.len() < ROW_PAGE || self.first.len() < self.first.capacity() {
            self.first.push(row);
        } else if let Some(page) = self.tail.last_mut().filter(|page| page.len() < ROW_PAGE) {
            page.push(row);
        } else {
            let mut page = Vec::with_capacity(ROW_PAGE);
            page.push(row);
            self.tail.push(page);
        }
    }

    fn get(&self, position: usize) -> Option<&Row> {
        if position < self.first.len() {
            return self.first.get(position);
        }
        let offset = position - self.first.len();
        self.tail.get(offset / ROW_PAGE)?.get(offset % ROW_PAGE)
    }

    pub(crate) fn into_table(self) -> Vec<Row> {
        if self.tail.is_empty() {
            return self.first;
        }
        let mut table = Vec::with_capacity(self.len);
        table.extend(self.first);
        for page in self.tail {
            table.extend(page);
        }
        table
    }
}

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
    fn probe(&self, rows: &Rows, name: &str) -> Option<(usize, bool)> {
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
    fn reserve(&mut self, rows: &Rows, more: usize) {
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
    fn insert(&mut self, rows: &Rows, position: u32) {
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
    fn get(&self, rows: &Rows, name: &str) -> Option<usize> {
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
    rows: Rows,
    /// Each row's value as a scope binding, made when an expression first reads it.
    read: Vec<ReadPage>,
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
    /// The binding at a push position, for incremental enumeration checks.
    pub(crate) fn row(&self, position: usize) -> Option<&Row> {
        self.rows.get(position)
    }

    /// Make room for `more` rows, so a written array's rows are allocated once, at their size,
    /// instead of by doubling.
    pub(crate) fn reserve(&mut self, more: usize) {
        self.rows.reserve(more);
        self.index.reserve(&self.rows, more);
    }

    /// Append the row `(name, value)`; it is the binding of `name` from now on.
    pub(crate) fn push(&mut self, name: Arc<str>, value: Value) {
        let position = self.rows.len;
        self.rows.push((name, value));
        if position.is_multiple_of(READ_PAGE) {
            self.read.push(OnceCell::new());
        }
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

    /// A paged table needs a second allocation to become contiguous.
    pub(crate) fn is_paged(&self) -> bool {
        !self.rows.tail.is_empty()
    }

    /// Discard all lookup storage without making a contiguous copy yet.
    pub(crate) fn into_rows(self) -> Rows {
        self.rows
    }

    /// The table, rows in push order.
    pub(crate) fn into_table(self) -> Vec<(Arc<str>, Value)> {
        self.into_rows().into_table()
    }

    /// The position of `name`'s latest row.
    fn position(&self, name: &str) -> Option<usize> {
        if self.unindexed {
            return (0..self.rows.len)
                .rev()
                .find(|&i| self.rows.get(i).is_some_and(|(row, _)| &**row == name));
        }
        self.index.get(&self.rows, name)
    }
}

impl Bindings for SiblingBindings {
    fn lookup(&self, name: &str) -> Option<&EvalResult> {
        let position = self.position(name)?;
        let (_, value) = self.rows.get(position)?;
        let page = self
            .read
            .get(position / READ_PAGE)?
            .get_or_init(|| Box::new(std::array::from_fn(|_| OnceCell::new())));
        let cell = &page[position % READ_PAGE];
        Some(cell.get_or_init(|| Box::new(EvalResult::Scalar(value.clone()))))
    }
}

#[cfg(test)]
#[path = "sibling_bindings_tests.rs"]
mod tests;
