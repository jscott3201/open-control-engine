//! The Library's committed replay witnesses, declared as the design note's section 1.6 does
//! (`docs/design/frame-cadence.md`), and the counts of its table.
//!
//! The fixture holds only the frame times of the 64 files, and names the Library commit they were
//! read at. A witness's text says what its host does; the declarations here follow the texts:
//! frames on the half tick for `jitter_half_tick`, a new run at the restart time for `restart`,
//! and a run from zero for the rest.

#[path = "support/rig.rs"]
#[allow(dead_code)] // Each test binary uses the part of the rig it needs.
mod rig;

use std::collections::BTreeMap;

use oce_cadence::{Cadence, Tolerance};
use rig::Rig;

const FRAME_TIMES: &str = include_str!("fixtures/library_witness_frame_times.txt");

struct Witness {
    class: &'static str,
    period: f64,
    times: Vec<f64>,
}

fn witnesses() -> Vec<Witness> {
    FRAME_TIMES
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split(' ');
            let _card = fields.next().unwrap();
            let class = fields.next().unwrap();
            let period = fields.next().unwrap().parse().unwrap();
            let times = fields.map(|time| time.parse().unwrap()).collect();
            Witness {
                class,
                period,
                times,
            }
        })
        .collect()
}

/// How a column of the table declares a file.
#[derive(Clone, Copy)]
enum Declared {
    /// The quarter (the default), at the phase of the host the file's text describes.
    QuarterAtHostPhase,
    /// The half at that phase.
    HalfAtHostPhase,
    /// The half with the phase half a period off the rule's grid.
    HalfOffTheGrid,
}

const COLUMNS: [Declared; 3] = [
    Declared::QuarterAtHostPhase,
    Declared::HalfAtHostPhase,
    Declared::HalfOffTheGrid,
];

impl Witness {
    fn cadence(&self, declared: Declared) -> Cadence {
        let host_phase = match self.class {
            "jitter_half_tick" => self.period / 2.0,
            "restart" => self.times[0],
            _ => 0.0,
        };
        let (t0, tolerance) = match declared {
            Declared::QuarterAtHostPhase => (host_phase, Tolerance::Quarter),
            Declared::HalfAtHostPhase => (host_phase, Tolerance::Half),
            Declared::HalfOffTheGrid => (self.period / 2.0, Tolerance::Half),
        };
        Cadence::new(t0, self.period, 3.2e9)
            .and_then(|quarter| quarter.with_tolerance(tolerance))
            .unwrap()
    }

    /// The flags of the file's frames, without frame `dropped` when one is named.
    fn flags(&self, declared: Declared, dropped: Option<usize>) -> Vec<bool> {
        let times: Vec<f64> = (0..self.times.len())
            .filter(|&frame| Some(frame) != dropped)
            .map(|frame| self.times[frame])
            .collect();
        Rig::new(self.cadence(declared)).run(&times)
    }
}

#[test]
fn the_fixture_holds_the_64_files_and_their_frames() {
    let witnesses = witnesses();
    assert_eq!(witnesses.len(), 64);
    let mut frames: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for witness in &witnesses {
        let class = frames.entry(witness.class).or_default();
        class.0 += 1;
        class.1 += witness.times.len();
        assert!(witness.times.is_sorted(), "{}", witness.class);
    }
    let expected = [
        ("dropped_frame", (8, 2_200)),
        ("event_lost_in_dropped_frame", (8, 1_372)),
        ("float_noise", (8, 1_192)),
        ("jitter_across_grid", (8, 1_192)),
        ("jitter_half_tick", (8, 1_188)),
        ("long_gap", (8, 1_359)),
        ("restart", (8, 712)),
        ("two_dropped_frames", (8, 2_176)),
    ];
    assert_eq!(frames.into_iter().collect::<Vec<_>>(), expected);
}

#[test]
fn the_false_frames_of_each_class_are_the_notes_table() {
    let mut counted: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    for witness in witnesses() {
        let class = counted.entry(witness.class).or_default();
        for (column, declared) in COLUMNS.into_iter().enumerate() {
            let flags = witness.flags(declared, None);
            class[column] += flags.iter().filter(|flag| !**flag).count();
        }
    }
    let table = [
        ("dropped_frame", [24, 24, 24]),
        ("event_lost_in_dropped_frame", [8, 8, 8]),
        ("float_noise", [0, 0, 588]),
        ("jitter_across_grid", [0, 0, 588]),
        ("jitter_half_tick", [1_188, 0, 0]),
        ("long_gap", [8, 8, 8]),
        ("restart", [0, 0, 8]),
        ("two_dropped_frames", [24, 24, 24]),
    ];
    let totals = table.iter().fold([0; 3], |mut totals, (_, row)| {
        for (total, count) in totals.iter_mut().zip(row) {
            *total += count;
        }
        totals
    });
    assert_eq!(totals, [1_252, 64, 1_248]);
    assert_eq!(counted.into_iter().collect::<Vec<_>>(), table);
}

#[test]
fn the_three_declarations_read_false_on_the_same_frames_where_a_text_names_a_drop() {
    for witness in witnesses() {
        let named = [
            "dropped_frame",
            "two_dropped_frames",
            "event_lost_in_dropped_frame",
            "long_gap",
        ];
        if !named.contains(&witness.class) {
            continue;
        }
        let [quarter, half, off_the_grid] = COLUMNS.map(|declared| witness.flags(declared, None));
        assert_eq!(quarter, half, "{}", witness.class);
        assert_eq!(quarter, off_the_grid, "{}", witness.class);
        // Each false frame comes after an interval of more than one period.
        let intervals = witness.times.windows(2).map(|pair| pair[1] - pair[0]);
        for (flag, interval) in quarter[1..].iter().zip(intervals) {
            assert_eq!(!flag, interval > witness.period * 1.5, "{}", witness.class);
        }
        assert!(quarter[0]);
    }
}

/// Drops each interior frame of the files whose texts name no drop, one at a time, and counts the
/// frames after a drop that still read true.
#[test]
fn only_the_half_with_the_phase_off_the_grid_masks_a_dropped_frame() {
    let mut masked: BTreeMap<&str, [(usize, usize); 3]> = BTreeMap::new();
    for witness in witnesses() {
        let unnamed = [
            "float_noise",
            "jitter_across_grid",
            "jitter_half_tick",
            "restart",
        ];
        if !unnamed.contains(&witness.class) {
            continue;
        }
        let class = masked.entry(witness.class).or_default();
        for (column, declared) in COLUMNS.into_iter().enumerate() {
            for dropped in 1..witness.times.len() - 1 {
                // Without the dropped frame, the one after it has the dropped one's place.
                let after_the_drop = witness.flags(declared, Some(dropped))[dropped];
                class[column].0 += 1;
                class[column].1 += usize::from(after_the_drop);
            }
        }
    }
    let expected = [
        ("float_noise", [(1_176, 0), (1_176, 0), (1_176, 4)]),
        ("jitter_across_grid", [(1_176, 0), (1_176, 0), (1_176, 4)]),
        ("jitter_half_tick", [(1_172, 0), (1_172, 0), (1_172, 0)]),
        ("restart", [(696, 0), (696, 0), (696, 0)]),
    ];
    assert_eq!(masked.into_iter().collect::<Vec<_>>(), expected);
}
