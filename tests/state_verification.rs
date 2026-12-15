//! Repository-only assertions for integration binaries which cannot use `cfg(test)` internals.
//! Nothing here returns words, accepts expected words or modifies an engine.

use crate::Engine;
use oce_graph::blob::Executable;

/// Completed comparisons for the two Stage refusal schedules.
#[derive(Default)]
pub struct Refusals([usize; 2]);

impl Refusals {
    /// Panics if the finished replay latched Stage despite refusing all three rows.
    pub fn finished(&mut self, engine: &Engine, scheduled: bool) {
        assert!(engine.state.words.get(6) == Some(&0), "Stage latched");
        self.0[usize::from(scheduled)] += 1;
    }

    /// True only after exactly one live comparison per schedule.
    pub fn complete(self) -> bool {
        self.0 == [1, 1]
    }
}

/// The seed image, owned independently of its consumed engine.
pub struct Seed(Vec<u64>);

/// Candidate length and retry comparisons, made outside the allocator cap.
#[derive(Default)]
pub struct Reservations {
    candidates: usize,
    retries: [usize; 2],
}

impl Reservations {
    /// Panics unless the Reference candidate installed its full arena.
    pub fn installed(&mut self, engine: &Engine) {
        assert_eq!(engine.state.words.len(), 131_072);
        self.candidates += 1;
    }

    /// Capture before moving the loaded engine into a seed.
    pub fn initial(engine: &Engine) -> Seed {
        Seed(engine.state.words.clone())
    }

    /// Panics on a changed retry image.
    pub fn retry(&mut self, initial: Seed, engine: &Engine, mode: crate::ExecutionMode) {
        assert!(initial.0 == engine.state.words, "seed image changed");
        self.retries[usize::from(mode == crate::ExecutionMode::Checked)] += 1;
    }

    /// Panics unless the candidate and both retry paths ran.
    pub fn verify(self) {
        assert_eq!(self.candidates, 1);
        assert_eq!(self.retries, [1, 1]);
    }
}

/// Named/slot comparisons and an ordered witness for a separate entry execution.
#[derive(Default)]
pub struct History {
    rows: Vec<Vec<u64>>,
    consumed: usize,
}

#[derive(PartialEq, Eq)]
struct Difference {
    row: usize,
    index: usize,
    named: u64,
    entry: u64,
}

fn difference(row: usize, left: &[u64], right: &[u64]) -> Option<Difference> {
    assert_eq!(left.len(), right.len(), "arena length at row {row}");
    left.iter()
        .zip(right)
        .enumerate()
        .find_map(|(index, (&named, &entry))| {
            (named != entry).then_some(Difference {
                row,
                index,
                named,
                entry,
            })
        })
}

impl History {
    /// Panics if independent named and slot loads or transitions disagree.
    pub fn capture(&mut self, named: &Engine, slots: &Engine) {
        assert!(
            named.state.words == slots.state.words,
            "slot mismatch at row {}",
            self.rows.len()
        );
        self.rows.push(named.state.words.clone());
    }

    /// Panics if a live entry row is extra or differs.
    pub fn compare(&mut self, entry: &Executable<'_>) {
        let row = self.consumed;
        let named = &self.rows[row];
        let actual = entry.state_words();
        if let Some(diff) = difference(row, named, actual) {
            panic!("entry mismatch at row {}, word {}", diff.row, diff.index);
        }
        self.consumed += 1;
    }

    /// Panics unless both paths compared every load and frame, including empty arenas.
    pub fn verify(&self, expected: usize) {
        assert!(expected > 0);
        assert_eq!(self.rows.len(), expected);
        assert_eq!(self.consumed, expected);
    }

    /// Stage-only negative controls. Panics unless the first differing row,
    /// position and both patterns identify each independently injected error.
    pub fn check_stage_controls(&self) {
        self.verify(10);
        for row in [0, 4] {
            let mut perturbed = self.rows.clone();
            let entry = self.rows[row][1];
            perturbed[row][1] ^= 1;
            let found = perturbed
                .iter()
                .zip(&self.rows)
                .enumerate()
                .find_map(|(i, (a, b))| difference(i, a, b));
            assert!(
                found
                    == Some(Difference {
                        row,
                        index: 1,
                        named: entry ^ 1,
                        entry
                    })
            );
        }
    }
}
