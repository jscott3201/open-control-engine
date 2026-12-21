//! What each recording must contain to tell a wrong step from a right one: a recording whose
//! outputs sit on a limit, or never wait on the clock, would pass under any step.
//!
//! Four claims are checked, each against a stated minimum:
//!
//! - a Real output takes at least 27 distinct values, half of the 55 frames, strictly
//!   inside its limits (the controllers' `yMin` and `yMax`; the other classes have none), so
//!   most frames carry the integral, the derivative or the filter state in their low bits;
//! - a controller's output is on a limit in at least two frames, so anti-windup is exercised,
//!   and a reset or trigger input that the class acts on rises at least twice after the first
//!   frame of a run (`PIDWithReset` in its PD mode has no integrator and ignores its trigger);
//! - a Boolean or Integer output differs, in at least two frames, from the same frame of a run
//!   with the same inputs and every step halved, or of one with every step doubled;
//! - for a class that accumulates steps, some kept state word (`state_words`) takes many
//!   distinct values: the accumulated time, the integral or the filter state, whose bits move
//!   with the step even where a thresholded output does not.
//!
//! These are necessary conditions. The evidence that each recording fails under a perturbed
//! step is the mutation table of the pull request that added it (GitHub #1233).

use super::*;

/// The limits a Real output must lie strictly inside to count: the controllers' `yMin` and
/// `yMax`, and no limit for the other classes.
fn limits(case: &Case) -> (f64, f64) {
    if case.class.starts_with("Reals.PID") {
        (-1.0, 1.0)
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    }
}

/// Fewest distinct values a Real output takes strictly inside its limits: half the 55 frames.
/// `Logical.Timer` and `Logical.TimerAccumulating` are held to 12, because their `y` is zero or
/// frozen while `u` is false.
fn least_distinct(case: &Case) -> usize {
    if case.class.starts_with("Logical.Timer") {
        12
    } else {
        27
    }
}

/// Fewest distinct values the busiest kept state word of a class that accumulates steps takes
/// over the recording, and `None` for `Logical.Timer` and `Integers.Stage`, which store
/// instants and take no step. Half the frames for a class on irregular steps; the output's 12
/// for `TimerAccumulating`, whose total is frozen while `u` is false; and 4 for a class on the
/// clock of quarters, whose timers take whole quarters and restart often (zero and three
/// lengths of wait).
fn least_accumulated(case: &Case) -> Option<usize> {
    match case.class {
        "Logical.Timer" | "Integers.Stage" => None,
        "Logical.TimerAccumulating" => Some(12),
        _ if on_quarters(case) => Some(4),
        _ => Some(27),
    }
}

/// Fewest frames in which a Boolean or Integer output differs from the same frame of a run
/// with the same inputs and every step halved, or of one with every step doubled: frames whose
/// value only elapsed time explains.
/// Two, so that no recording rests on a single threshold crossing; the recordings have 2 to 12.
const LEAST_TIMED_FRAMES: usize = 2;

/// The cases recorded for a one-shot warning word, with that word's index among the kept words.
/// `Derivative` sets its word at the first `T` below the floor, `MovingAverage` at the first
/// checkpoint it coalesces; a re-seed clears both.
const WARNING_WORDS: [(&str, usize); 2] = [
    ("reals_derivative_floored", 1),
    ("reals_moving_average_coalescing", 4),
];

#[test]
fn the_warning_word_cases_record_the_word_clear_and_set() {
    for (name, word) in WARNING_WORDS {
        let index = CASES.iter().position(|case| case.name == name).unwrap();
        let case = &CASES[index];
        let lines = record(index, case, ExecutionMode::Reference);
        let column = 2 + case.inputs.len() + case.outputs.len();
        let mut seen = std::collections::BTreeSet::new();
        for line in lines.lines() {
            let row: Vec<&str> = line.split('\t').collect();
            let kept: Vec<&str> = row[column][2..].split([',', '+']).collect();
            seen.insert(u64::from_str_radix(kept[word], 16).unwrap());
        }
        assert_eq!(seen, [0, 1].into(), "{name}");
    }
}

#[test]
fn the_recorded_sequences_exercise_what_they_claim() {
    let mut thin = Vec::new();
    for (index, case) in CASES.iter().enumerate() {
        let lines = record(index, case, ExecutionMode::Reference);
        let rows: Vec<Vec<&str>> = lines.lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(rows.len(), 55, "{}", case.name);
        let slow_lines = record_stretched(index, case, ExecutionMode::Reference, 0.5);
        let fast_lines = record_stretched(index, case, ExecutionMode::Reference, 2.0);
        let split = |lines: &'static str| -> Vec<Vec<&str>> {
            lines.lines().map(|l| l.split('\t').collect()).collect()
        };
        let slow = split(slow_lines.leak());
        let fast = split(fast_lines.leak());
        let time = |row: &Vec<&str>| f64::from_bits(u64::from_str_radix(row[1], 16).unwrap());
        assert_ne!(time(&rows[0]), 0.0, "{}: first frame at zero", case.name);
        // Pairs of consecutive frames of one run: not across the rewind or the resume.
        let consecutive = |pair: &&[Vec<&str>]| {
            pair[0][0] != "ahead" && pair[1][0] != "resumed-first" || pair[1][0] == "ahead"
        };
        let repeats = rows
            .windows(2)
            .filter(consecutive)
            .filter(|pair| time(&pair[0]) == time(&pair[1]))
            .count();
        assert!(repeats >= 2, "{}: {repeats} repeated times", case.name);
        let resumed = rows
            .iter()
            .position(|row| row[0] == "resumed-first")
            .unwrap();
        assert!(
            time(&rows[resumed]) < time(&rows[resumed - 1]),
            "{}: the resumed run starts earlier",
            case.name
        );
        let first_output = 2 + case.inputs.len();
        let (lo, hi) = limits(case);
        for (column, kind) in (first_output..).zip(case.outputs) {
            if *kind == "Real" {
                let inside: std::collections::BTreeSet<u64> = rows
                    .iter()
                    .map(|row| u64::from_str_radix(&row[column][2..], 16).unwrap())
                    .filter(|bits| {
                        let y = f64::from_bits(*bits);
                        y > lo && y < hi
                    })
                    .collect();
                if inside.len() < least_distinct(case) {
                    thin.push(format!(
                        "{}: output column {column} takes {} values inside its limits",
                        case.name,
                        inside.len()
                    ));
                }
                if case.class.starts_with("Reals.PID") {
                    let limited = rows.len()
                        - rows
                            .iter()
                            .filter(|row| {
                                let y = f64::from_bits(
                                    u64::from_str_radix(&row[column][2..], 16).unwrap(),
                                );
                                y > lo && y < hi
                            })
                            .count();
                    if limited < 2 {
                        thin.push(format!("{}: {limited} frames on a limit", case.name));
                    }
                }
            } else {
                let timed = (0..rows.len())
                    .filter(|&row| {
                        rows[row][column] != slow[row][column]
                            || rows[row][column] != fast[row][column]
                    })
                    .count();
                if timed < LEAST_TIMED_FRAMES {
                    thin.push(format!(
                        "{}: output column {column} depends on the clock in {timed} frames",
                        case.name
                    ));
                }
            }
        }
        if let Some(least) = least_accumulated(case) {
            let state = first_output + case.outputs.len();
            let words = |row: &Vec<&str>| -> Vec<String> {
                let listed = row[state][2..].split('+').next().unwrap_or("");
                listed.split(',').map(str::to_owned).collect()
            };
            let most = (0..words(&rows[0]).len())
                .map(|word| {
                    let values: std::collections::BTreeSet<String> =
                        rows.iter().map(|row| words(row)[word].clone()).collect();
                    values.len()
                })
                .max()
                .unwrap_or(0);
            if most < least {
                thin.push(format!(
                    "{}: no state word takes more than {most} values",
                    case.name
                ));
            }
        }
        // `PIDWithReset` without an integrator (the PD case) ignores its trigger, so a claim about
        // the trigger's rises would say nothing there.
        let resets = case.class == "Reals.IntegratorWithReset"
            || (case.class == "Reals.PIDWithReset" && !case.name.ends_with("_pd"));
        if resets {
            // The trigger is the last input: it must rise after the first frame of a run.
            let trigger = first_output - 1;
            let rises = rows
                .windows(2)
                .filter(consecutive)
                .filter(|pair| pair[0][trigger] == "b:0" && pair[1][trigger] == "b:1")
                .count();
            if rises < 2 {
                thin.push(format!("{}: the trigger rises {rises} times", case.name));
            }
        }
    }
    assert!(thin.is_empty(), "thin recordings:\n{}", thin.join("\n"));
}
