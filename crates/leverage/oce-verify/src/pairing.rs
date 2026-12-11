//! One-to-one warning pairing within an executed tick, class and code. In priority order
//! (more optional selectors, then earlier declaration), augment if possible, retaining all
//! earlier successes. An augmenting path exists exactly when this prefix can gain a match;
//! hence every prefix has maximum rank, giving the greatest matched-bit vector at maximum
//! cardinality. Then freeze each successful expectation's earliest feasible ordinal: a
//! displaced owner must have an augmenting path that leaves the frozen prefix untouched.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use oce_replay::DiagnosticRow;

use crate::bind::{BoundDiagnostic, BoundExpectation};

/// Results in declaration and emission order respectively.
pub(crate) struct Pairing {
    /// Chosen emission ordinal for each expectation, including windows as `None`.
    pub(crate) emission: Vec<Option<usize>>,
    /// Whether each emission is consumed.
    pub(crate) taken: Vec<bool>,
}

/// Class, code and tick are already equal inside a group.
fn matches_selectors(row: &DiagnosticRow, diagnostic: &BoundDiagnostic) -> bool {
    diagnostic
        .instance_path
        .as_ref()
        .is_none_or(|path| Some(path) == row.instance_path.as_ref())
        && diagnostic
            .message
            .as_ref()
            .is_none_or(|message| *message == row.message)
}

#[derive(Default)]
struct Group<'a> {
    expectations: Vec<(usize, &'a BoundDiagnostic)>,
    emissions: Vec<usize>,
}

/// No edges are stored. Queue, visitation stamps and assignments are reused for every retry.
struct Search<'a> {
    group: &'a Group<'a>,
    rows: &'a [DiagnosticRow],
    assigned: Vec<Option<usize>>,
    owner: Vec<Option<usize>>,
    seen: Vec<u64>,
    // (expectation, parent queue index, incoming row); the root has no incoming edge.
    queue: Vec<(usize, usize, usize)>,
    generation: u64,
    work: &'a mut u64,
}

#[derive(Debug)]
pub(crate) struct PairingLimit;

impl<'a> Search<'a> {
    fn new(group: &'a Group<'a>, rows: &'a [DiagnosticRow], work: &'a mut u64) -> Self {
        let count = group.expectations.len();
        Self {
            group,
            rows,
            work,
            assigned: vec![None; count],
            owner: vec![None; group.emissions.len()],
            seen: vec![0; count],
            queue: Vec::with_capacity(count),
            generation: 0,
        }
    }

    fn charge(&mut self) -> Result<(), PairingLimit> {
        *self.work = self.work.checked_sub(1).ok_or(PairingLimit)?;
        Ok(())
    }

    fn candidate(&self, expectation: usize, row: usize) -> bool {
        matches_selectors(
            &self.rows[self.group.emissions[row]],
            self.group.expectations[expectation].1,
        )
    }

    fn visit(
        &mut self,
        expectation: usize,
        parent: usize,
        incoming: usize,
    ) -> Result<(), PairingLimit> {
        self.charge()?;
        self.seen[expectation] = self.generation;
        self.queue.push((expectation, parent, incoming));
        Ok(())
    }

    fn assign(&mut self, expectation: usize, row: usize) -> Result<(), PairingLimit> {
        self.charge()?;
        self.owner[row] = Some(expectation);
        self.assigned[expectation] = Some(row);
        Ok(())
    }

    /// Move `root` to a free row, possibly by reassigning other unfrozen owners. Failed
    /// searches never change the matching. On a tie-break retry `root` owns the proposed
    /// row; its visitation stamp prevents ever taking that edge back.
    fn augment(&mut self, root: usize, frozen: usize) -> Result<bool, PairingLimit> {
        self.queue.clear();
        self.generation += 1;
        self.visit(root, 0, 0)?;
        let mut cursor = 0;
        while cursor < self.queue.len() {
            let (expectation, _, _) = self.queue[cursor];
            for row in 0..self.owner.len() {
                self.charge()?;
                if !self.candidate(expectation, row) {
                    continue;
                }
                if let Some(owner) = self.owner[row] {
                    if owner >= frozen && self.seen[owner] != self.generation {
                        self.visit(owner, cursor, row)?;
                    }
                } else {
                    let mut destination = row;
                    loop {
                        let (node, parent, incoming) = self.queue[cursor];
                        self.assign(node, destination)?;
                        if cursor == 0 {
                            return Ok(true);
                        }
                        destination = incoming;
                        cursor = parent;
                    }
                }
            }
            cursor += 1;
        }
        Ok(false)
    }

    fn solve(mut self) -> Result<Vec<Option<usize>>, PairingLimit> {
        for expectation in 0..self.assigned.len() {
            self.augment(expectation, 0)?;
        }
        for expectation in 0..self.assigned.len() {
            let Some(current) = self.assigned[expectation] else {
                continue;
            };
            self.charge()?;
            // `current` is feasible by construction. Try earlier rows, leaving it available
            // to the displaced owner or another member of its augmenting path.
            self.owner[current] = None;
            let mut chosen = current;
            for row in 0..current {
                self.charge()?;
                if !self.candidate(expectation, row) {
                    continue;
                }
                if let Some(owner) = self.owner[row]
                    && (owner < expectation || !self.augment(owner, expectation + 1)?)
                {
                    continue;
                }
                chosen = row;
                break;
            }
            self.assign(expectation, chosen)?;
        }
        Ok(self.assigned)
    }
}

pub(crate) fn pair(
    rows: &[DiagnosticRow],
    expectations: &[BoundExpectation],
    compared: u64,
    work: &mut u64,
) -> Result<Pairing, PairingLimit> {
    let mut emission = vec![None; expectations.len()];
    let mut taken = vec![false; rows.len()];
    let mut groups = BTreeMap::new();
    for (index, expectation) in expectations.iter().enumerate() {
        if let BoundExpectation::Diagnostic(d) = expectation
            && d.tick < compared
        {
            groups
                .entry((d.tick, d.block.as_str(), d.code.as_str()))
                .or_insert_with(Group::default)
                .expectations
                .push((index, d));
        }
    }
    for (ordinal, row) in rows.iter().enumerate() {
        if let Some(group) = groups.get_mut(&(row.frame, row.block.as_str(), row.code.as_str())) {
            group.emissions.push(ordinal);
        }
    }
    for group in groups.values_mut() {
        group.expectations.sort_unstable_by_key(|(index, d)| {
            (
                Reverse(u8::from(d.instance_path.is_some()) + u8::from(d.message.is_some())),
                *index,
            )
        });
        let assignments = Search::new(group, rows, work).solve()?;
        for ((index, _), assignment) in group.expectations.iter().zip(assignments) {
            if let Some(row) = assignment {
                emission[*index] = Some(group.emissions[row]);
                taken[group.emissions[row]] = true;
            }
        }
    }
    Ok(Pairing { emission, taken })
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod tests;
