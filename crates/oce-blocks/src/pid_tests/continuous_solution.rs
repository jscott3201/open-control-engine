//! `CDL.Reals.PID` against the continuous solution of a staircase error, at every frame period.
//!
//! `tests/fixtures/held_input/pid_frames.jsonl` is what
//!
//! ```text
//! python3 tools/pid-held-input-step/frames.py
//! ```
//!
//! prints, byte for byte. Its values come from `oracle.py` (exact rationals, the textbook closed
//! forms, one regime after another), which shares no code and no reformulation with the kernel, and
//! it knows no frame period. A frame at time `t` has to show the value of `t` whatever frames came
//! before it, as long as a frame falls on each change of the error.

use oce_model::SimpleController;
use serde_json::Value as Json;

use super::{pid_inputs, real, tick};
use crate::Pid;
use crate::pid::ControllerConfig;
use crate::tests::clocked_region::Region;

const CASES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/held_input/pid_frames.jsonl"
));

/// The bound on an output or a state, relative to the largest term behind it. A trace of up to 256
/// steps accumulates the rounding of each; the largest seen is `2.4e-15`.
const TOLERANCE: f64 = 1e-14;

/// The error from `t` on, and the output and the states at `t`.
struct Row {
    t: f64,
    e: f64,
    y: f64,
    /// The states of the mode, in the order of its state words.
    states: Vec<f64>,
}

struct Case {
    name: String,
    block: Pid,
    start: Row,
    grid: f64,
    rows: Vec<Row>,
    switches: Vec<u64>,
}

fn number(value: &Json) -> f64 {
    value
        .as_str()
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| panic!("a number as a string, got {value}"))
}

fn read(line: &str) -> Case {
    let case: Json = serde_json::from_str(line).expect("a JSON object");
    let get = |key: &str| number(&case[key]);
    let mode = case["mode"].as_str().expect("a mode");
    let present = |x_i: f64, x_d: f64| match mode {
        "PI" => vec![x_i],
        "PD" => vec![x_d],
        _ => vec![x_i, x_d],
    };
    let controller_type = match mode {
        "PI" => SimpleController::Pi,
        "PD" => SimpleController::Pd,
        "PID" => SimpleController::Pid,
        other => panic!("mode {other}"),
    };
    let rows = case["rows"].as_array().expect("rows").iter();
    Case {
        name: case["case"].as_str().expect("a name").to_owned(),
        block: Pid {
            config: ControllerConfig {
                controller_type,
                k: get("k"),
                ti: get("ti"),
                td: get("td"),
                ni: get("ni"),
                nd: get("nd"),
                y_min: get("y_min"),
                y_max: get("y_max"),
                ..ControllerConfig::default()
            },
        },
        start: Row {
            t: 0.0,
            e: get("e"),
            y: f64::NAN,
            states: present(get("x_i"), get("x_d")),
        },
        grid: get("grid"),
        rows: rows
            .map(|row| Row {
                t: number(&row[0]),
                e: number(&row[1]),
                y: number(&row[2]),
                states: row.as_array().expect("a row")[3..]
                    .iter()
                    .filter(|state| !state.is_null())
                    .map(number)
                    .collect(),
            })
            .collect(),
        switches: case["switches"]
            .as_array()
            .expect("switches")
            .iter()
            .map(|count| count.as_u64().expect("a count"))
            .collect(),
    }
}

fn cases() -> Vec<Case> {
    CASES.lines().map(read).collect()
}

impl Case {
    /// The size of the block's own terms over the trace, which rounding is measured against.
    fn scale(&self) -> f64 {
        let c = &self.block.config;
        self.rows
            .iter()
            .chain([&self.start])
            .flat_map(|row| [c.k * row.e, c.k * c.nd * row.e])
            .chain(self.start.states.iter().copied())
            .fold(1.0, |scale: f64, term| scale.max(term.abs()))
    }

    /// The frames of the period `every * grid`: those and the ones on which the error changes.
    fn frames(&self, every: usize) -> impl Iterator<Item = &Row> {
        let mut held = self.start.e;
        self.rows.iter().enumerate().filter_map(move |(at, row)| {
            let changes = row.e != held;
            held = row.e;
            let last = at + 1 == self.rows.len();
            (changes || last || (at + 1).is_multiple_of(every)).then_some(row)
        })
    }

    /// Runs the block at that period and returns the largest error over the scale.
    fn largest_error(&self, every: usize) -> f64 {
        let mut words: Vec<u64> = self.start.states.iter().map(|x| x.to_bits()).collect();
        words.push(self.start.e.to_bits());
        let mut region = Region::after(words, self.start.t);
        let scale = self.scale();
        let mut largest: f64 = 0.0;
        for row in self.frames(every) {
            let y = real(&tick(
                &self.block,
                &pid_inputs(row.e, 0.0),
                &mut region,
                row.t,
            ));
            largest = largest.max((y - row.y).abs() / scale);
            for (word, exact) in region.iter().zip(&row.states) {
                largest = largest.max((f64::from_bits(*word) - exact).abs() / scale);
            }
        }
        largest
    }
}

#[test]
fn every_frame_period_shows_the_continuous_solution() {
    for case in cases() {
        // From the grid itself to one frame a segment, however long that is.
        for every in [1, 2, 3, 4, 7, 8, 16, 64, usize::MAX] {
            let error = case.largest_error(every);
            assert!(
                error <= TOLERANCE,
                "{}, a frame every {every} times {} s: {error:e}",
                case.name,
                case.grid
            );
        }
    }
}

#[test]
fn the_cases_cover_each_mode_in_each_place_and_up_to_four_switches_in_one_interval() {
    let cases = cases();
    for mode in [
        SimpleController::Pi,
        SimpleController::Pd,
        SimpleController::Pid,
    ] {
        let of_mode = || {
            cases
                .iter()
                .filter(move |case| case.block.config.controller_type == mode)
        };
        let shows = |at: fn(&ControllerConfig, f64) -> bool| {
            of_mode().any(|case| case.rows.iter().any(|row| at(&case.block.config, row.y)))
        };
        assert!(shows(|c, y| y == c.y_max), "{mode:?} at the upper limit");
        assert!(shows(|c, y| y == c.y_min), "{mode:?} at the lower limit");
        assert!(shows(|c, y| c.y_min < y && y < c.y_max), "{mode:?} between");
    }
    let mut counts: Vec<u64> = cases
        .iter()
        .flat_map(|case| case.switches.clone())
        .collect();
    counts.sort_unstable();
    counts.dedup();
    assert_eq!(counts, [0, 1, 2, 3, 4]);
}
