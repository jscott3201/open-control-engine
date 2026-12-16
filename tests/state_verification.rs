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
pub struct History {
    fixture: String,
    rows: Vec<Vec<u64>>,
    consumed: usize,
    first: Option<Difference>,
}

#[derive(PartialEq, Eq)]
struct Difference {
    row: usize,
    index: usize,
    named: u64,
    entry: u64,
}

fn mismatch(fixture: &str, path: &str, row: usize, index: usize) -> ! {
    if row == 0 {
        panic!("{fixture}: {path} mismatch at load, word {index}");
    }
    panic!(
        "{fixture}: {path} mismatch at frame {}, word {index}",
        row - 1
    );
}

fn difference(
    fixture: &str,
    path: &str,
    row: usize,
    left: &[u64],
    right: &[u64],
) -> Option<Difference> {
    let first = left
        .iter()
        .zip(right)
        .enumerate()
        .find_map(|(index, (&named, &entry))| {
            (named != entry).then_some(Difference {
                row,
                index,
                named,
                entry,
            })
        });
    if first.is_none() && left.len() != right.len() {
        mismatch(fixture, path, row, left.len().min(right.len()));
    }
    first
}

impl History {
    /// Start an empty history labelled for mismatch diagnostics.
    pub fn new(fixture: &str) -> Self {
        Self {
            fixture: fixture.to_owned(),
            rows: Vec::new(),
            consumed: 0,
            first: None,
        }
    }

    /// Panics if independent named and slot loads or transitions disagree.
    pub fn capture(&mut self, named: &Engine, slots: &Engine) {
        let row = self.rows.len();
        if let Some(diff) = difference(
            &self.fixture,
            "slot",
            row,
            &named.state.words,
            &slots.state.words,
        ) {
            mismatch(&self.fixture, "slot", row, diff.index);
        }
        self.rows.push(named.state.words.clone());
    }

    /// Retain the first live mismatch for verification. Panics on extra rows.
    pub fn compare(&mut self, entry: &Executable<'_>) {
        let row = self.consumed;
        let named = &self.rows[row];
        let actual = entry.state_words();
        let diff = difference(&self.fixture, "entry", row, named, actual);
        if self.first.is_none() {
            self.first = diff;
        }
        self.consumed += 1;
    }

    fn verify_count(&self, expected: usize) {
        assert!(expected > 0);
        assert_eq!(self.rows.len(), expected);
        assert_eq!(self.consumed, expected);
    }

    /// Panics unless every load and frame agreed, including empty arenas.
    pub fn verify(&self, expected: usize) {
        if let Some(diff) = &self.first {
            mismatch(&self.fixture, "entry", diff.row, diff.index);
        }
        self.verify_count(expected);
    }

    /// Replay Stage twice after clean parity, perturbing only the private copy.
    /// Panics unless the live driver finds the exact first difference each time.
    /// Returns any execution or observation error from the driver.
    pub fn check_stage_controls(
        &self,
        mut replay: impl FnMut(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.verify(10);
        for row in [0, 4] {
            let mut perturbed = Self::new(&self.fixture);
            perturbed.rows.clone_from(&self.rows);
            let entry = self.rows[row][1];
            perturbed.rows[row][1] ^= 1;
            replay(&mut perturbed)?;
            perturbed.verify_count(10);
            assert!(
                perturbed.first
                    == Some(Difference {
                        row,
                        index: 1,
                        named: entry ^ 1,
                        entry
                    }),
                "Stage live comparison missed the control at row {row}, word 1"
            );
        }
        Ok(())
    }
}
