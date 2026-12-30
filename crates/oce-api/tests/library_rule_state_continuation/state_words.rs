//! Every state word of the classes these rules hold, lost from a capture one at a time.
//!
//! A restart test proves nothing about a word that holds 0 at every one of its restart points: a
//! capture that loses the word is then the same capture. So this test takes the runs that the
//! modules beside it restart ([`runs`]), sets one state word of a capture to 0, restores the
//! capture and continues to the end of the run, with the comparison the restart tests make. Each
//! word needs a restart point where that is noticed: the restore refuses the capture, or an output
//! or a warning differs from Run A. A difference in the state bytes alone does not count.
//!
//! No word is excused, but for the slots of a checkpoint ring that no run fills. Those are 0 in
//! every capture, and the same slots of a smaller ring are walked ([`Regions::rests_at_zero`]).

use super::*;
use crate::state_old_layout::snapshot_bytes::{TRAILER_BYTES, reseal};
use oce_api::inspect_blob;

/// What each word of a region holds, in the order of the block's state contract.
const CLASSES: [(&str, &[&str]); 7] = [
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
    (
        "CDL.Logical.Sources.SampleTrigger",
        &["sample index", "started and warned flags"],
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
const CHECKPOINT_INTEGRAL: &str = "checkpoint integral";

/// The runs whose captures are damaged. Each has its own restart test, or is a part of a sweep, and
/// is restarted there from a fresh load at every one of its points: so a fresh load covers every
/// word that the test below finds noticed. A run whose restarts are children of a seed does not
/// belong here.
fn runs() -> Vec<Run> {
    let mut runs: Vec<Run> = scenarios(&AHU_0016)
        .into_iter()
        .map(|scenario| Run::restarted_at_every_tick(AHU_0016, scenario))
        .collect();
    runs.extend([
        sampled_window::late_start(),
        sampled_window::changes_between_samples(),
        level_counter::starts_of_a_held_status(),
        level_counter::starts_at_a_sample(),
        delay_expiry::expired_within_the_tolerance(),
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
    /// Children of one load restart the run; its own restart test loads the document each time.
    seed: RunSeed,
    /// The state words of the whole program.
    words: usize,
}

/// One stateful block of a subject.
struct Place {
    subject: usize,
    /// Its first word among the state words of the program.
    first: usize,
    /// Its instance path, by which a refusal names it.
    path: String,
}

/// Every block of one class with one region length.
struct Regions {
    class: String,
    len: usize,
    at: Vec<Place>,
}

/// The program's stateful blocks as `(class, words, instance path)`, in the order of the state
/// words.
fn stateful_blocks(engine: &Engine) -> Vec<(String, usize, String)> {
    let summary = inspect_blob(&engine.compile_blob().unwrap().bytes).unwrap();
    let named = engine.topology().blocks;
    assert_eq!(summary.instances.len(), named.len());
    let blocks = summary.instances.iter().zip(&named);
    blocks
        .map(|(block, named)| {
            let class = summary.classes[block.class as usize].class_path.clone();
            assert_eq!(class, *named.class_iri);
            (block, class, named.instance_path.to_string())
        })
        .filter(|(block, ..)| block.stateful)
        .map(|(block, class, path)| (class, block.state_words as usize, path))
        .collect()
}

fn subjects_and_regions(runs: Vec<Run>) -> (Vec<Subject>, Vec<Regions>) {
    let mut subjects = Vec::new();
    let mut regions: Vec<Regions> = Vec::new();
    for run in runs {
        let engine = load(&run.rule);
        let mut words = 0;
        for (class, len, path) in stateful_blocks(&engine) {
            let place = Place {
                subject: subjects.len(),
                first: words,
                path,
            };
            words += len;
            let same = |region: &&mut Regions| region.class == class && region.len == len;
            match regions.iter_mut().find(same) {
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

    /// Restart after `point` from a capture that lost `word` of the block at `place`.
    fn restart_without(&self, point: u64, place: &Place, word: usize) -> Seen {
        let capture = self.capture(point);
        let at = self.offset(capture, place.first + word);
        // A negative zero that loses its sign has lost no number.
        if [0, (-0.0f64).to_bits()].contains(&read(capture, at)) {
            return Seen::SameCapture;
        }
        let mut damaged = capture.to_vec();
        damaged[at..at + 8].fill(0);
        reseal(&mut damaged);
        let snapshot = EngineStateSnapshot::from_bytes(&damaged).unwrap();
        let mut engine = self.seed.fresh_engine().unwrap();
        match engine.restore_state(&snapshot) {
            Ok(()) => {}
            Err(OcError::State {
                source: EngineStateError::InvalidBlockState { block, detail, .. },
                ..
            }) if block == place.path => return Seen::Refused(detail),
            Err(other) => panic!("{} word {word}: not its contract: {other:?}", place.path),
        }
        let left = departure(&mut engine, &self.run.scenario, &self.a, point + 1);
        match left.outputs {
            Some(_) => Seen::Differs,
            None => Seen::Nothing,
        }
    }
}

/// What a host sees of a restart from a capture that lost a word.
#[derive(Debug, PartialEq)]
enum Seen {
    /// The word was 0 already, so nothing is lost.
    SameCapture,
    Nothing,
    /// The state contract of the word's own block refuses the capture, with this detail.
    Refused(String),
    /// An output or a warning.
    Differs,
}

fn read(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

impl Regions {
    /// What the words hold, those of a checkpoint ring left out. Panics when the engine reports a
    /// region of another length than [`CLASSES`] has names for.
    fn names(&self) -> &'static [&'static str] {
        let (class, len) = (&self.class, self.len);
        let (_, names) = CLASSES
            .iter()
            .find(|(named, _)| named == class)
            .unwrap_or_else(|| panic!("{class} has no entry in CLASSES"));
        if class == MOVING_AVERAGE {
            let ring = len.checked_sub(names.len()).unwrap();
            assert!(ring > 0 && ring.is_multiple_of(2), "{class}: {len} words");
        } else {
            assert_eq!(len, names.len(), "{class}: the words of a region");
        }
        names
    }

    /// What `word` holds, and the ring slot when it is a checkpoint's.
    fn holds(&self, word: usize) -> (&'static str, Option<usize>) {
        let names = self.names();
        if let Some(name) = names.get(word) {
            return (name, None);
        }
        let (slot, capacity) = (word - names.len(), (self.len - names.len()) / 2);
        if slot < capacity {
            ("checkpoint time", Some(slot))
        } else {
            (CHECKPOINT_INTEGRAL, Some(slot - capacity))
        }
    }

    /// Restart without `word` at every point of every block here, up to the first restart that
    /// notices.
    fn sweep(&self, subjects: &[Subject], word: usize) -> Seen {
        let mut seen = Seen::SameCapture;
        for place in &self.at {
            let subject = &subjects[place.subject];
            for point in &subject.run.points {
                match subject.restart_without(*point, place, word) {
                    Seen::SameCapture => {}
                    Seen::Nothing => seen = Seen::Nothing,
                    noticed => return noticed,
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
        let last = |at: &Place| subjects[at.subject].run.points.iter().max().copied();
        let reached = self.at.iter().filter_map(last).max().unwrap() as usize + 1;
        let first_integral = slot == 0 && holds == CHECKPOINT_INTEGRAL;
        2 * reached < self.len && (slot >= reached || first_integral)
    }
}

/// The words of `runs` that a capture can lose without a restart noticing, and those that hold
/// something though [`Regions::rests_at_zero`] says not.
fn unnoticed(runs: Vec<Run>) -> Vec<String> {
    let (subjects, regions) = subjects_and_regions(runs);
    for (class, _) in CLASSES {
        let held = regions.iter().any(|region| region.class == class);
        assert!(held, "no run holds a {class}");
    }
    let mut findings = Vec::new();
    for region in &regions {
        for word in 0..region.len {
            let (holds, slot) = region.holds(word);
            let resting = slot.is_some_and(|slot| region.rests_at_zero(&subjects, holds, slot));
            let finding = match (region.sweep(&subjects, word), resting) {
                (Seen::SameCapture, true) | (Seen::Refused(_) | Seen::Differs, false) => continue,
                (_, true) => "does not rest at 0",
                (Seen::SameCapture, false) => "holds 0 at every restart point",
                (Seen::Nothing, false) => "can be lost unnoticed",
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

/// The refusals that the walk takes for noticed on a window, each for its own reason. One error
/// variant carries them all, so the detail tells them apart.
#[test]
fn a_window_without_its_start_its_first_checkpoint_or_its_ring_length_is_refused_as_such() {
    for run in [
        moving_average_window::late_start(),
        moving_average_window::wrapped_ring(),
    ] {
        let (subjects, regions) = subjects_and_regions(vec![run]);
        let window = regions.iter().find(|r| r.class == MOVING_AVERAGE).unwrap();
        for (word, reason) in [
            (1, "no longer covers the window start"),
            (3, "ring head/length"),
            (6, "precedes the start time"),
        ] {
            let seen = subjects[0].restart_without(0, &window.at[0], word);
            let Seen::Refused(detail) = &seen else {
                panic!("word {word}: {seen:?}");
            };
            assert!(detail.contains(reason), "word {word}: {detail}");
        }
    }
}
