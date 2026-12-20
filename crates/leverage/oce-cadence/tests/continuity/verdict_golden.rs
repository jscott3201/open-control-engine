//! The golden table of verdicts, compared byte for byte (`../fixtures/verdicts.txt`): the examples
//! of the note's sections 1.2 and 1.7, and excerpts of the Library witnesses of section 1.6.
//!
//! Two renderings are held to the file: the reference tracker's and the crate's. No switch writes
//! the file: after a change to the cases, take the left side of the failed assertion of
//! `the_reference_tracker_gives_the_table`, once the change to the rules is meant.

use std::fmt::Write as _;

use oce_cadence as built;

use crate::beside::declared;
use crate::rules::{Break, Marks, Reason, Rules, Tracker};
use crate::windows::{Cadence, MaxGap, Schedule, Tolerance};

const TABLE: &str = include_str!("../fixtures/verdicts.txt");
const WITNESSES: &str = include_str!("../fixtures/library_witness_frame_times.txt");
const HEADER: &str = "\
# Verdicts for frames run in order, each accepted by an engine that takes every time not before its last.
# A case line names the declaration. Each line below it is one frame:
# time, flag, reason, missed windows, margin, causes. Reals are the 16 hexadecimal digits of their bits.
";

/// One frame's verdict as the table writes it.
struct Line {
    continuous: bool,
    reason: &'static str,
    missed: u64,
    margin: f64,
    causes: String,
}

fn cadence(t0: f64, period: f64, tolerance: Tolerance) -> Schedule {
    let quarter = Cadence::new(t0, period, 3.2e9).unwrap();
    Schedule::Cadence(quarter.with_tolerance(tolerance).unwrap())
}

/// The frames of one witness file of CHW-0009, whose period is 60 s.
fn witness(class: &str) -> Vec<f64> {
    let line = WITNESSES
        .lines()
        .find(|line| line.starts_with(&format!("CHW-0009 {class} ")))
        .unwrap();
    line.split(' ')
        .skip(3)
        .map(|time| time.parse().unwrap())
        .collect()
}

/// The cases: a name, a declaration, the frame times, and how many of the first frames run
/// without a line in the table.
fn cases() -> Vec<(String, Schedule, Vec<f64>, usize)> {
    let minutes = |tolerance| cadence(0.0, 60.0, tolerance);
    let frames = |gap| Schedule::MaxGap(MaxGap::frames_with_gap(0.0, 60.0, gap).unwrap());
    let quarter = Tolerance::Quarter;
    let mut cases = vec![
        (
            "a dropped frame, quarter",
            minutes(quarter),
            vec![0.0, 60.0, 180.0, 240.0],
        ),
        (
            "one frame for two instants, half",
            minutes(Tolerance::Half),
            vec![30.0, 150.0],
        ),
        (
            "a late first frame, quarter",
            minutes(quarter),
            vec![120.0, 180.0],
        ),
        (
            "an unplaced frame, quarter",
            minutes(quarter),
            vec![0.0, 60.0, 80.0, 120.0],
        ),
        (
            "two frames in a window, quarter",
            minutes(quarter),
            vec![0.0, 55.0, 65.0, 65.0, 120.0],
        ),
        (
            "a late frame between windows, quarter",
            minutes(quarter),
            vec![0.0, 60.0, 140.0, 180.0],
        ),
        (
            "a late frame in the next window, quarter",
            minutes(quarter),
            vec![0.0, 60.0, 170.0, 180.0],
        ),
        (
            "only the instant, zero tolerance",
            minutes(Tolerance::Seconds(0.0)),
            vec![0.0, 60.0, 120.5, 180.0],
        ),
        (
            "a dropped frame, frames at the default gap",
            frames(90.0),
            vec![0.0, 65.0, 175.0, 235.0],
        ),
        (
            "a dropped frame, frames at a gap of 110 s",
            frames(110.0),
            vec![0.0, 65.0, 175.0, 235.0],
        ),
        (
            "an extra frame over two drops, frames",
            frames(90.0),
            vec![0.0, 60.0, 150.0, 240.0],
        ),
        ("a late first frame, frames", frames(90.0), vec![15.5, 75.5]),
    ]
    .into_iter()
    .map(|(name, schedule, times)| (name.to_owned(), schedule, times, 0))
    .collect::<Vec<_>>();
    // Section 1.6: the first frames of four witness classes under its three declarations, and the
    // frames around the first drop of a fifth.
    for class in [
        "float_noise",
        "jitter_across_grid",
        "jitter_half_tick",
        "restart",
        "dropped_frame",
    ] {
        let times = witness(class);
        let host_phase = match class {
            "jitter_half_tick" => 30.0,
            "restart" => times[0],
            _ => 0.0,
        };
        let shown = if class == "dropped_frame" {
            let drop = (1..times.len()).find(|&frame| times[frame] - times[frame - 1] > 90.0);
            drop.unwrap() + 2
        } else {
            6
        };
        for (name, t0, tolerance) in [
            ("quarter at the host's phase", host_phase, quarter),
            ("half at the host's phase", host_phase, Tolerance::Half),
            ("half, phase half off the grid", 30.0, Tolerance::Half),
        ] {
            let name = format!("witness CHW-0009 {class}, {name}");
            // Only the last six frames are written, but all of them run.
            let unwritten = shown.saturating_sub(6);
            let schedule = cadence(t0, 60.0, tolerance);
            cases.push((name, schedule, times[..shown].to_vec(), unwritten));
        }
    }
    cases
}

/// The table, from whatever gives the lines of a case's frames.
fn render(mut verdicts: impl FnMut(&Schedule, &[f64]) -> Vec<Line>) -> String {
    let mut text = String::from(HEADER);
    for (name, schedule, times, unwritten) in cases() {
        writeln!(text, "case: {name}").unwrap();
        let lines = verdicts(&schedule, &times);
        for (time, line) in times.iter().zip(lines).skip(unwritten) {
            writeln!(
                text,
                "{:016x} {} {} {} {:016x} [{}]",
                time.to_bits(),
                line.continuous,
                line.reason,
                line.missed,
                line.margin.to_bits(),
                line.causes
            )
            .unwrap();
        }
    }
    text
}

const CAUSES: [(&str, Break, built::Break); 7] = [
    ("MissedPoll", Break::MissedPoll, built::Break::MissedPoll),
    (
        "LapsedSubscription",
        Break::LapsedSubscription,
        built::Break::LapsedSubscription,
    ),
    ("Restore", Break::Restore, built::Break::Restore),
    ("Reanchor", Break::Reanchor, built::Break::Reanchor),
    ("ClockStep", Break::ClockStep, built::Break::ClockStep),
    ("Refused", Break::Refused, built::Break::Refused),
    ("Other", Break::Other, built::Break::Other),
];

fn names(has: impl Fn(usize) -> bool) -> String {
    let held: Vec<&str> = (0..CAUSES.len())
        .filter(|&cause| has(cause))
        .map(|cause| CAUSES[cause].0)
        .collect();
    held.join(" ")
}

#[test]
fn the_reference_tracker_gives_the_table() {
    let rendered = render(|schedule, times| {
        let mut tracker = Tracker::new(Rules::NOTE, *schedule);
        let mut marks = Marks {
            last_frame: None,
            reanchors: 0,
        };
        times
            .iter()
            .map(|&time| {
                let verdict = tracker.verdict(time, marks).unwrap();
                marks.last_frame = Some(time);
                tracker.accept(verdict.token).unwrap();
                Line {
                    continuous: verdict.continuous,
                    reason: match verdict.reason {
                        Reason::Continuous => "Continuous",
                        Reason::Pending => "Pending",
                        Reason::Missed => "Missed",
                        Reason::Unplaced => "Unplaced",
                    },
                    missed: verdict.missed,
                    margin: verdict.margin,
                    causes: names(|cause| verdict.breaks.has(CAUSES[cause].1)),
                }
            })
            .collect()
    });
    assert_eq!(rendered, TABLE);
}

#[test]
fn the_crate_gives_the_table_byte_for_byte() {
    let rendered = render(|schedule, times| {
        let mut tracker = built::FrameContinuity::new(declared(schedule));
        let mut last_frame_time = None;
        times
            .iter()
            .map(|&time| {
                let marks = built::EngineMarks::new(last_frame_time);
                let verdict = tracker.verdict(time, marks).unwrap();
                last_frame_time = Some(time);
                tracker.accept(verdict.token).unwrap();
                Line {
                    continuous: verdict.continuous,
                    reason: match verdict.reason {
                        built::Reason::Continuous => "Continuous",
                        built::Reason::Pending => "Pending",
                        built::Reason::Missed => "Missed",
                        built::Reason::Unplaced => "Unplaced",
                    },
                    missed: verdict.missed,
                    margin: verdict.margin,
                    causes: names(|cause| verdict.breaks.contains(CAUSES[cause].2)),
                }
            })
            .collect()
    });
    assert_eq!(rendered, TABLE);
}
