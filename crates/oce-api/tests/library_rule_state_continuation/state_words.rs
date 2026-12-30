//! Every state word of the classes these rules hold, lost from a capture one at a time.
//!
//! A restart test proves nothing about a word that holds 0 at every one of its restart points: a
//! capture that loses the word is then the same capture. So this test takes the runs that the
//! modules beside it restart ([`runs`]), sets one state word of a capture to 0, restores the
//! capture and continues to the end of the run, with the comparison the restart tests make. Each
//! word needs a restart point where that is noticed: the restore refuses the capture, or an output
//! or a warning differs from Run A. A difference in the state bytes alone does not count.
//!
//! A word whose loss no run can show is in [`INERT_WHEN_LOST`] with the reason, and is corrupted to
//! 1 instead, which has to be noticed. The list is exact: a word on it whose loss is noticed fails
//! the test too.

use super::*;
use crate::state_old_layout::snapshot_bytes::{TRAILER_BYTES, reseal};
use oce_api::{RunSeed, inspect_blob};

/// What each word of a region holds, in the order of the block's state contract.
const CLASSES: [(&str, &[&str]); 6] = [
    (
        "CDL.Discrete.Sampler",
        &["held sample", "grid origin", "sample index", "initialized"],
    ),
    (
        "CDL.Discrete.UnitDelay",
        &[
            "held output",
            "staged sample",
            "grid origin",
            "sample index",
            "initialized",
        ],
    ),
    ("CDL.Integers.Change", &["previous u"]),
    (
        "CDL.Integers.OnCounter",
        &["count", "previous trigger", "previous reset", "has history"],
    ),
    (
        "CDL.Logical.TrueDelay",
        &["elapsed time", "previous u", "held output"],
    ),
    // Then the ring: the checkpoint times, and as many checkpoint integrals.
    (
        MOVING_AVERAGE,
        &[
            "integral of u",
            "start time",
            "ring head",
            "ring length",
            "coalesced warning given",
            "held u",
        ],
    ),
];

const MOVING_AVERAGE: &str = "CDL.Reals.MovingAverage";

/// The words whose loss cannot change what a host sees, and why.
const INERT_WHEN_LOST: [(&str, &str, &str); 2] = [
    (
        "CDL.Integers.OnCounter",
        "previous reset",
        "while a reset level is held the count is y_start, and a reset that seems to rise again sets \
         it to y_start. (A reset that falls with a sample and rises within the same instant, \
         Not(SampleTrigger), can leave another count; that goes with event iteration, issue #1166.)",
    ),
    (
        "CDL.Logical.TrueDelay",
        "held output",
        "while the output is held the elapsed time rests at delayTime, and gives the same output. \
         The next frame's state bytes do differ.",
    ),
];

/// The runs whose captures are damaged. Each has its own restart test, or is a part of a sweep.
fn runs() -> Vec<Run> {
    let mut runs: Vec<Run> = scenarios(&AHU_0016)
        .into_iter()
        .map(|scenario| Run::restarted_at_every_tick(AHU_0016, scenario))
        .collect();
    runs.extend([
        sampled_window::late_start(),
        sampled_window::changes_between_samples(),
        level_counter::starts_of_a_held_status(),
        moving_average_window::late_start(),
        moving_average_window::wrapped_ring(),
    ]);
    runs.extend(moving_average_window::coalesced_checkpoints());
    runs
}

/// A run with what a damaged capture is judged by.
struct Subject {
    run: Run,
    a: Vec<Row>,
    /// Children of one load restart the run; the restart tests load the document each time.
    seed: RunSeed,
    /// The state words of the whole program.
    words: usize,
}

/// Every block of one class with one region length, as `(subject, first word)`.
struct Regions {
    class: String,
    len: usize,
    at: Vec<(usize, usize)>,
}

/// The program's stateful blocks as `(class, words)`, in the order of the state words.
fn stateful_blocks(engine: &Engine) -> Vec<(String, usize)> {
    let summary = inspect_blob(&engine.compile_blob().unwrap().bytes).unwrap();
    let class = |index: u32| summary.classes[index as usize].class_path.clone();
    let stateful = summary.instances.iter().filter(|block| block.stateful);
    stateful
        .map(|block| (class(block.class), block.state_words as usize))
        .collect()
}

fn subjects_and_regions(runs: Vec<Run>) -> (Vec<Subject>, Vec<Regions>) {
    let mut subjects = Vec::new();
    let mut regions: Vec<Regions> = Vec::new();
    for run in runs {
        let engine = load(&run.rule);
        let mut words = 0;
        for (class, len) in stateful_blocks(&engine) {
            let place = (subjects.len(), words);
            words += len;
            match regions
                .iter_mut()
                .find(|r| r.class == class && r.len == len)
            {
                Some(region) => region.at.push(place),
                None => regions.push(Regions {
                    class,
                    len,
                    at: vec![place],
                }),
            }
        }
        subjects.push(Subject {
            a: uninterrupted(&run.rule, &run.scenario),
            seed: engine.into_run_seed().map_err(|(_, error)| error).unwrap(),
            run,
            words,
        });
    }
    (subjects, regions)
}

impl Subject {
    fn capture(&self, point: u64) -> &[u8] {
        self.a[point as usize].state.as_deref().unwrap()
    }

    /// Where state word `word` of the program lies in a capture: the words end twelve bytes (the
    /// skipped total and the flags) before the trailer, behind their count.
    fn offset(&self, capture: &[u8], word: usize) -> usize {
        let first = capture.len() - TRAILER_BYTES - 12 - 8 * self.words;
        assert_eq!(read(capture, first - 8), self.words as u64, "the count");
        first + 8 * word
    }

    /// Restart after `point` from a capture that holds `value` in `word`.
    fn restart_with(&self, point: u64, word: usize, value: u64) -> Seen {
        let capture = self.capture(point);
        let at = self.offset(capture, word);
        let held = read(capture, at);
        // A negative zero that loses its sign has lost no number.
        if held == value || (value == 0 && held == (-0.0f64).to_bits()) {
            return Seen::SameCapture;
        }
        let mut damaged = capture.to_vec();
        damaged[at..at + 8].copy_from_slice(&value.to_le_bytes());
        reseal(&mut damaged);
        let snapshot = EngineStateSnapshot::from_bytes(&damaged).unwrap();
        let mut engine = self.seed.fresh_engine().unwrap();
        if let Err(error) = engine.restore_state(&snapshot) {
            return Seen::Notice(format!("refused: {error}"));
        }
        let left = departure(&mut engine, &self.run.scenario, &self.a, point + 1);
        left.outputs.map_or(Seen::Nothing, |(_, row)| {
            Seen::Notice(format!("differs at {} s", row.time))
        })
    }
}

/// What a host sees of a restart from a damaged capture.
enum Seen {
    /// The capture held the value already, so it is not damaged.
    SameCapture,
    Nothing,
    /// The refusal, or when an output or a warning first differs.
    Notice(String),
}

fn read(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

impl Regions {
    /// What `word` holds, and the ring slot when it is a checkpoint's.
    fn holds(&self, word: usize) -> (&'static str, Option<usize>) {
        let (_, names) = CLASSES
            .iter()
            .find(|(class, _)| *class == self.class)
            .unwrap_or_else(|| panic!("{} has no entry in CLASSES", self.class));
        if let Some(name) = names.get(word) {
            return (name, None);
        }
        assert_eq!(self.class, MOVING_AVERAGE, "word {word} has no name");
        let (slot, capacity) = (word - names.len(), (self.len - names.len()) / 2);
        if slot < capacity {
            ("checkpoint time", Some(slot))
        } else {
            ("checkpoint integral", Some(slot - capacity))
        }
    }

    /// Restart with `value` in `word` at every point of every block here, up to the first restart
    /// that notices.
    fn sweep(&self, subjects: &[Subject], word: usize, value: u64) -> Seen {
        let mut seen = Seen::SameCapture;
        for (subject, first) in &self.at {
            let subject = &subjects[*subject];
            for point in &subject.run.points {
                match subject.restart_with(*point, first + word, value) {
                    Seen::SameCapture => {}
                    Seen::Nothing => seen = Seen::Nothing,
                    Seen::Notice(what) => {
                        let (rule, name) = (subject.run.rule.id, &subject.run.scenario.name);
                        let time = subject.a[*point as usize].time;
                        return Seen::Notice(format!(
                            "{rule} / {name} / restart after {time} s: {what}"
                        ));
                    }
                }
            }
        }
        seen
    }

    /// Whether a checkpoint's word rests at 0 in every capture of a ring that no run fills: in a
    /// slot that no checkpoint has reached, and as the integral at the first checkpoint, which
    /// starts at 0. The ring of a declared period is full, and has none.
    fn rests_at_zero(&self, subjects: &[Subject], holds: &str, slot: usize) -> bool {
        // A capture after tick `n` of a run holds at most `n + 1` checkpoints.
        let last = |at: &(usize, usize)| subjects[at.0].run.points.iter().max().copied();
        let reached = self.at.iter().filter_map(last).max().unwrap() as usize + 1;
        let first_integral = slot == 0 && holds == "checkpoint integral";
        2 * reached < self.len && (slot >= reached || first_integral)
    }
}

/// The words of `runs` that a capture can lose, or have corrupted, without a restart noticing, and
/// the words that are noticed though [`INERT_WHEN_LOST`] or [`Regions::rests_at_zero`] says not.
fn unnoticed(runs: Vec<Run>) -> Vec<String> {
    let (subjects, regions) = subjects_and_regions(runs);
    for (class, _) in CLASSES {
        assert!(
            regions.iter().any(|region| region.class == class),
            "{class}"
        );
    }
    let mut findings = Vec::new();
    for region in &regions {
        for word in 0..region.len {
            let (holds, slot) = region.holds(word);
            let resting = slot.is_some_and(|slot| region.rests_at_zero(&subjects, holds, slot));
            let inert = INERT_WHEN_LOST
                .iter()
                .any(|(class, name, _)| *class == region.class && *name == holds);
            let finding = match region.sweep(&subjects, word, 0) {
                Seen::Notice(what) if inert || resting => format!("is not inert: {what}"),
                Seen::Notice(_) => continue,
                Seen::SameCapture if resting => continue,
                _ if inert => match region.sweep(&subjects, word, 1) {
                    Seen::Notice(_) => continue,
                    _ => "can be corrupted to 1 unnoticed".to_owned(),
                },
                Seen::SameCapture => "holds 0 at every restart point".to_owned(),
                Seen::Nothing => "can be lost unnoticed".to_owned(),
            };
            let slot = slot.map_or(String::new(), |slot| format!(", slot {slot}"));
            let (class, len) = (&region.class, region.len);
            findings.push(format!(
                "{class} word {word} of {len} ({holds}{slot}) {finding}"
            ));
        }
    }
    findings
}

#[test]
fn every_state_word_lost_from_a_capture_is_noticed_by_a_restart() {
    let findings = unnoticed(runs());
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}
