//! `PID` and `PIDWithReset` against OpenModelica and against the project's own reference, at
//! several frame periods (issue #1216).
//!
//! Both classes hold the error of a frame until the next one and take the exact response of their
//! equations to it: a limited output that can leave and reach a limit several times inside one
//! frame, with the anti-windup path acting only at a limit (`docs/design/pid-held-input-step.md`).
//! Three witnesses answer the same inputs here:
//!
//! - **the reference**, `*.reference.csv`: `tools/pid-held-input-step/pilots.py`, exact rationals
//!   and decimal exponentials through `oracle.py`. The expected values are these;
//! - **the solver**: OpenModelica 1.27.1 runs the pinned classes under cvode at four tolerances
//!   (`regenerate.sh ... pid-step`);
//! - **the engine**, through the facade.
//!
//! Each pair is compared, so a disagreement says which of the three stands alone. Four pilots run in
//! eight runs. Each holds a `PID` and a `PIDWithReset` with `reverseActing = false`, which is its
//! mirror in all but `crossing`:
//!
//! | Run | Inputs | Frame periods of the engine |
//! | --- | --- | --- |
//! | `released` | the default PI held at a limit, released, back at it and released again | 0.25, 1, 2 s |
//! | `crossing` | the default PI from one limit through the band to the other; beside it a PID with no parameter at its default. From 8 s, the trigger true from the start, a reset where the error steps | 0.25, 1, 2 s |
//! | `four_switches` | a PID through four switches under one error | 0.5, 8 and 48 s, all four in one frame |
//! | `zero_error.period-*` | the default PID with an error of 0 after a kick of its derivative term | 0.25, 5, 20, 60, 900 s |
//!
//! The solver knows no frame period. The first three pilots change their inputs only where every
//! period has a frame, so one table is read at each. In `zero_error` a row of inputs is a frame, and
//! every period has a run of its own.
//!
//! `pid_step.sweep.csv` holds, per run, frame period and tolerance, the largest difference at any
//! frame, in the output's unit:
//!
//! | Column | Between |
//! | --- | --- |
//! | `engine_solver` | the outputs of the engine and of OpenModelica |
//! | `reference_solver` | the outputs of the reference and of OpenModelica |
//! | `reference_solver_x_i` | their integrator states, which a limited output hides |
//! | `engine_reference` | the outputs of the engine and of the reference |
//! | `delay` | the outputs of the engine at the frames and at the solver's `row_time`s |
//! | `at_switches` | the solver's `x_i` error at the two ends of an interval with a switch |
//! | `steps` | (the solver's step count, from its log) |
//!
//! `pid_step.mistakes.csv` holds what the [wrong versions](Version) of the step would have shown.
//! Both tables are worked out again here; `OCE_BLESS_HELD_INPUTS=1` rewrites them.
//!
//! `Limiter.mo` writes its switch as `smooth(0, noEvent(..))`, so the solver steps over each kink of
//! the output. A step that holds one is repeated, shorter, until its error passes the same test as any
//! other, so a kink adds no more than the steps around it (`at_switches`), and the bound of the steps
//! covers it.

mod mistakes;
mod pilots;
mod readings;

use super::readings::Trace;
use super::{
    Columns, Table, assert_digest, assert_record, assert_whole_log, compare_outputs, engine,
    raw_times,
};
use pilots::{PidRun, RUNS, SWEEP};
use readings::Version;

const TEMPLATE: &[u8] =
    include_bytes!("../../../../tools/openmodelica-event-reference/events/simulate_pid_step.mos");
/// The log of a whole run, with placeholders for its settings and `#` for the solver's counts.
const WHOLE_LOG: &str =
    include_str!("../../../../tools/openmodelica-event-reference/events/simulate_pid_step.log");

/// The bound of the engine against the reference, for one step a frame: the rounding of up to 97
/// steps in binary64. The largest difference is 2.1e-15, in `four_switches`, where the derivative
/// term is 10 times the filter state's distance from the error and so shows its rounding 10 times.
/// The errors of the steps add up, so `n` steps a frame get `n` times the bound.
const ROUNDING: f64 = 1e-14;

const OUTPUTS: [(&str, bool); 2] = [("y", false), ("y_resettable", false)];
const STATES: [&str; 2] = ["x_i", "x_i_resettable"];
const INPUTS: [&str; 3] = ["u_s", "u_m", "trigger"];

/// Every `step`th of `values`.
fn every(values: &[f64], step: usize) -> Vec<f64> {
    values.iter().copied().step_by(step).collect()
}

/// The largest distance between two sets of columns.
fn largest(a: &Columns, b: &Columns) -> f64 {
    let pairs = a.iter().flatten().zip(b.iter().flatten());
    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

impl PidRun {
    fn table(&self, text: &str) -> Table {
        Table::of_frames(text, self.rows, self.start, self.row_period)
    }

    fn reference(&self) -> Table {
        self.table(self.reference)
    }

    /// OpenModelica's tables, loosest tolerance first.
    fn solver(&self) -> [Table; 4] {
        self.runs.each_ref().map(|run| {
            let table = self.table(run.canonical);
            assert_eq!(table.names[1], "row_time");
            table
        })
    }

    fn tightest(&self) -> Table {
        let [.., last] = self.solver();
        last
    }

    /// The engine's two outputs on frames `step` rows apart, at the instants of the column `at`,
    /// with `parts` equal steps from one frame to the next.
    fn engine(&self, table: &Table, at: &str, step: usize, parts: u32) -> Columns {
        self.engine_at(table, at, parts, |column| every(column, step))
    }

    /// The engine's two outputs with a frame at each row that `rows` picks from a column.
    fn engine_at(
        &self,
        table: &Table,
        at: &str,
        parts: u32,
        rows: impl Fn(&[f64]) -> Vec<f64>,
    ) -> Columns {
        let instants = rows(&table.column(at));
        let run = |instance| {
            let inputs: Vec<Vec<f64>> = table.inputs(instance);
            let inputs: Vec<Vec<f64>> = inputs.iter().map(|column| rows(column)).collect();
            engine(instance, &inputs, &instants, parts)
        };
        self.instances.iter().flat_map(run).collect()
    }

    /// `y` and `x_i` of both controllers in the textbook form, on frames `step` rows apart.
    fn textbook(&self, step: usize, version: Version) -> [Columns; 2] {
        let table = self.reference();
        let times = every(&table.column("time"), step);
        let inputs = INPUTS.map(|name| every(&table.column(name), step));
        let trace = Trace {
            times: &times,
            inputs: &inputs,
        };
        let shown = self.laws.each_ref().map(|law| law.show(&trace, version));
        let [[y, x_i], [y_resettable, x_i_resettable]] = shown;
        [vec![y, y_resettable], vec![x_i, x_i_resettable]]
    }

    fn period(&self, step: usize) -> f64 {
        self.row_period * step as f64
    }

    fn place(&self, step: usize) -> String {
        format!("{} at {} s frames,", self.stem, self.period(step))
    }
}

/// The two outputs, or the two states, of `table` on frames `step` rows apart.
fn outputs(table: &Table, step: usize) -> Columns {
    let names = OUTPUTS.iter();
    names
        .map(|(name, _)| every(&table.column(name), step))
        .collect()
}

fn states(table: &Table, step: usize) -> Columns {
    STATES.map(|name| every(&table.column(name), step)).to_vec()
}

/// The numbers of switches in each interval that ends at a frame, for both controllers.
fn switches(table: &Table, step: usize) -> [Vec<f64>; 2] {
    ["switches", "switches_resettable"].map(|name| {
        let column = table.column(name);
        let frames = (0..column.len()).step_by(step);
        frames
            .map(|k| column[(k + 1).saturating_sub(step)..=k].iter().sum())
            .collect()
    })
}

#[test]
fn the_three_witnesses_are_given_the_same_inputs() {
    for run in &RUNS {
        let reference = run.reference();
        for table in run.solver() {
            for name in INPUTS {
                assert_eq!(table.column(name), reference.column(name), "{}", run.stem);
            }
        }
        // The inputs change only where every frame period has a frame.
        for step in run.frames {
            for column in INPUTS.map(|name| reference.column(name)) {
                let changes = (1..run.rows).filter(|&k| column[k] != column[k - 1]);
                let missed: Vec<usize> = changes.filter(|k| !k.is_multiple_of(*step)).collect();
                assert!(missed.is_empty(), "{} {missed:?}", run.place(*step));
            }
        }
    }
}

#[test]
fn engine_reference_and_openmodelica_agree_in_pairs_at_every_frame() {
    for run in &RUNS {
        let (reference, solver) = (run.reference(), run.tightest());
        for &step in run.frames {
            let place = run.place(step);
            let (exact, solved) = (outputs(&reference, step), outputs(&solver, step));
            let hold = |a: &Columns, b: &Columns, bound: f64| {
                compare_outputs(&place, &OUTPUTS, a, b, bound)
                    .unwrap_or_else(|what| panic!("{what}"));
            };
            hold(&exact, &solved, run.bound.total());
            hold(
                &states(&reference, step),
                &states(&solver, step),
                run.bound.total(),
            );
            // The engine's own frames may be finer than those the inputs change at.
            for parts in [1, 4, 16] {
                let engine = run.engine(&reference, "time", step, parts);
                hold(&engine, &exact, ROUNDING * f64::from(parts));
                hold(&engine, &solved, run.bound.total());
            }
        }
    }
}

/// A host may miss frames. Here they are 1 to 7 rows apart, in turn, with one at every change of an
/// input; in every other run the period is constant.
#[test]
fn on_uneven_frames_the_engine_gives_the_same_answers() {
    for run in RUNS.iter().filter(|run| run.frames.len() > 1) {
        let (reference, solver) = (run.reference(), run.tightest());
        let inputs = INPUTS.map(|name| reference.column(name));
        let changes = |k: usize| inputs.iter().any(|column| column[k] != column[k - 1]);
        let mut gaps = [3, 2, 7, 5, 1].into_iter().cycle();
        let (mut rows, mut next) = (vec![0], 1);
        for k in 1..run.rows {
            if k == next || changes(k) {
                rows.push(k);
                next = k + gaps.next().expect("a gap");
            }
        }
        let pick = |column: &[f64]| -> Vec<f64> { rows.iter().map(|&k| column[k]).collect() };
        let table = |table: &Table| -> Columns {
            OUTPUTS.map(|(name, _)| pick(&table.column(name))).to_vec()
        };
        let engine = run.engine_at(&reference, "time", 1, pick);
        let place = format!("{} at rows {rows:?},", run.stem);
        for (witness, bound) in [(&reference, ROUNDING), (&solver, run.bound.total())] {
            compare_outputs(&place, &OUTPUTS, &engine, &table(witness), bound)
                .unwrap_or_else(|what| panic!("{what}"));
        }
    }
}

/// The step count in a run's log.
fn steps(log: &str) -> u32 {
    let line = log.lines().find(|line| line.ends_with(" steps taken"));
    let mut words = line.expect("LOG_STATS").split_whitespace().rev().skip(2);
    let count = words.next().expect("a count");
    count.parse().expect("a whole number")
}

/// The largest error of the solver's `x_i` at an end of an interval with a switch in it.
fn error_at_switches(reference: &Table, solver: &Table) -> f64 {
    let (exact, solved) = (states(reference, 1), states(solver, 1));
    let mut largest = 0.0_f64;
    for (index, switches) in switches(reference, 1).iter().enumerate() {
        for k in (1..switches.len()).filter(|&k| switches[k] > 0.0) {
            for end in [k - 1, k] {
                largest = largest.max((exact[index][end] - solved[index][end]).abs());
            }
        }
    }
    largest
}

/// One line of the sweep table.
struct Line {
    engine_solver: f64,
    reference_solver: f64,
    reference_solver_x_i: f64,
    engine_reference: f64,
    delay: f64,
    at_switches: f64,
    steps: u32,
}

/// The lines of `run` at one frame period, loosest tolerance first.
fn lines(run: &PidRun, step: usize) -> [Line; 4] {
    let reference = run.reference();
    let exact = outputs(&reference, step);
    let engine = run.engine(&reference, "time", step, 1);
    let solver = run.solver();
    std::array::from_fn(|index| {
        let table = &solver[index];
        let solved = outputs(table, step);
        Line {
            engine_solver: largest(&engine, &solved),
            reference_solver: largest(&exact, &solved),
            reference_solver_x_i: largest(&states(&reference, step), &states(table, step)),
            engine_reference: largest(&engine, &exact),
            delay: largest(&engine, &run.engine(table, "row_time", step, 1)),
            at_switches: error_at_switches(&reference, table),
            steps: steps(run.runs[index].log),
        }
    })
}

fn sweep_table() -> String {
    let mut text = String::from(
        "run,frame_period,tolerance,engine_solver,reference_solver,reference_solver_x_i,\
         engine_reference,delay,at_switches,steps\n",
    );
    for run in &RUNS {
        for &step in run.frames {
            for (line, tolerance) in lines(run, step).iter().zip(run.runs) {
                text.push_str(&format!(
                    "{},{},{},{:.2e},{:.2e},{:.2e},{:.1e},{:.1e},{:.2e},{}\n",
                    run.stem,
                    run.period(step),
                    tolerance.tolerance,
                    line.engine_solver,
                    line.reference_solver,
                    line.reference_solver_x_i,
                    line.engine_reference,
                    line.delay,
                    line.at_switches,
                    line.steps,
                ));
            }
        }
    }
    text
}

/// Compares `table` with the committed file, or writes it.
fn assert_or_bless(file: &str, table: &str, committed: &str) {
    if oce_bless::enabled("OCE_BLESS_HELD_INPUTS") {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/open_modelica/reals_pid")
            .join(file);
        std::fs::write(path, table).expect("bless");
    } else {
        assert_eq!(table, committed, "{file}");
    }
}

#[test]
fn the_sweep_table_is_what_the_three_witnesses_give() {
    assert_or_bless("pid_step.sweep.csv", &sweep_table(), SWEEP);
}

/// OpenModelica comes closer to both others with each tighter tolerance, in the outputs and in the
/// states, takes more steps for it, and ends within the two parts of the bound.
#[test]
fn openmodelica_converges_to_the_reference_and_to_the_engine_at_every_frame_period() {
    for run in &RUNS {
        for &step in run.frames {
            let place = run.place(step);
            let lines = lines(run, step);
            for pair in lines.windows(2) {
                let [loose, tight] = pair else { unreachable!() };
                assert!(tight.engine_solver < loose.engine_solver, "{place}");
                assert!(tight.reference_solver < loose.reference_solver, "{place}");
                let states = [loose, tight].map(|line| line.reference_solver_x_i);
                assert!(states[1] < states[0], "{place}");
                assert!(tight.at_switches < loose.at_switches, "{place}");
                assert!(tight.steps > loose.steps, "{place}");
            }
            let [.., last] = &lines;
            assert!(last.delay <= run.bound.delay, "{place} {}", last.delay);
            for error in [
                last.reference_solver,
                last.reference_solver_x_i,
                last.at_switches,
            ] {
                assert!(error <= run.bound.solver, "{place} {error}");
            }
        }
    }
}

#[test]
fn moving_one_engine_value_by_ten_times_the_bound_fails_both_comparisons() {
    for run in &RUNS {
        let (reference, solver) = (run.reference(), run.tightest());
        for &step in run.frames {
            let place = run.place(step);
            let engine = run.engine(&reference, "time", step, 1);
            for (witness, bound) in [(&reference, ROUNDING), (&solver, run.bound.total())] {
                let witness = outputs(witness, step);
                for (index, (name, _)) in OUTPUTS.into_iter().enumerate() {
                    for k in 0..engine[index].len() {
                        for by in [10.0 * bound, -10.0 * bound] {
                            let mut moved = engine.clone();
                            moved[index][k] += by;
                            let refused =
                                compare_outputs(&place, &OUTPUTS, &moved, &witness, bound)
                                    .expect_err("a moved value is refused");
                            let at = format!("{place} {name}, frame {k}:");
                            assert!(refused.starts_with(&at), "{refused}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn the_textbook_form_of_the_step_is_what_the_other_witnesses_show() {
    for run in &RUNS {
        let (reference, solver) = (run.reference(), run.tightest());
        for &step in run.frames {
            let place = run.place(step);
            let [y, x_i] = run.textbook(step, Version::Held);
            for (witness, bound) in [(&reference, 10.0 * ROUNDING), (&solver, run.bound.total())] {
                for (held, right) in [(&y, outputs(witness, step)), (&x_i, states(witness, step))] {
                    compare_outputs(&place, &OUTPUTS, held, &right, bound)
                        .unwrap_or_else(|what| panic!("{what}"));
                }
            }
        }
    }
}

/// The defect that review found in the first version of the step: an error of 0 after a kick of
/// the derivative term has to let the output off its limit, however long the frame is. The first
/// frame of `zero_error` is the kick, and the error is 0 until the next one.
#[test]
fn an_error_of_zero_lets_the_output_off_its_limit_at_every_frame_period() {
    let runs: Vec<&PidRun> = RUNS
        .iter()
        .filter(|run| run.model == "PIDZeroErrorPilot")
        .collect();
    let periods: Vec<f64> = runs.iter().map(|run| run.row_period).collect();
    assert_eq!(periods, [0.25, 5.0, 20.0, 60.0, 900.0]);
    for run in runs {
        let reference = run.reference();
        let exact = outputs(&reference, 1);
        let missed = &run.textbook(1, Version::FirstSwitchMissed)[0];
        for (index, limit) in [1.0, 0.0].into_iter().enumerate() {
            for parts in [1, 16] {
                let y = &run.engine(&reference, "time", 1, parts)[index];
                assert_eq!(y[0], limit, "{}: the kick", run.stem);
                assert!((y[1] - limit).abs() > 0.01, "{}: {}", run.stem, y[1]);
                let last = run.rows - 1;
                for k in [1, last] {
                    let distance = (y[k] - exact[index][k]).abs();
                    assert!(distance <= ROUNDING * f64::from(parts), "{}", run.stem);
                }
            }
            // The step that misses the leave goes back to the limit, with a time constant of 0.45 s.
            if run.row_period >= 5.0 {
                assert!((missed[index][1] - limit).abs() < 1e-4, "{}", run.stem);
            }
        }
    }
}

/// How often the output of a controller leaves or reaches a limit inside one frame, at most.
#[test]
fn a_frame_holds_up_to_four_switches() {
    let most = |stem: &str, step: usize| {
        let run = RUNS.iter().find(|run| run.stem == stem).expect("a run");
        assert!(run.frames.contains(&step));
        switches(&run.reference(), step).map(|column| column.into_iter().fold(0.0, f64::max))
    };
    assert_eq!(most("released", 1), [1.0; 2]);
    assert_eq!(most("crossing", 1), [1.0; 2]);
    assert_eq!(most("crossing", 8), [2.0, 3.0]);
    assert_eq!(most("four_switches", 1), [1.0; 2]);
    assert_eq!(most("four_switches", 96), [4.0; 2]);
    for run in RUNS.iter().filter(|run| run.model == "PIDZeroErrorPilot") {
        assert_eq!(most(run.stem, 1), [2.0; 2], "{}", run.stem);
    }
}

/// `Limiter.mo` writes its choice as `smooth(0, noEvent(..))`, so the solver steps over every
/// switch and its raw result has no row there. The rows between frames in `zero_error` are the
/// pilot's own restarts of cvode, which stops after 1000 steps without an event.
#[test]
fn the_solver_steps_over_every_switch_without_an_event() {
    for run in &RUNS {
        let period = run.row_period;
        // Every start is a whole number of periods.
        let place = |t: f64| t - (t / period).round() * period;
        let mut between: Vec<f64> = raw_times(run.raw)
            .into_iter()
            .filter(|t| place(*t).abs() > 1e-6)
            .collect();
        between.dedup();
        if run.model != "PIDZeroErrorPilot" {
            assert!(between.is_empty(), "{}: {between:?}", run.stem);
            continue;
        }
        assert_eq!(between.len(), run.rows, "{}: {between:?}", run.stem);
        for (k, t) in between.iter().enumerate() {
            let restart = k as f64 * period + f64::min(2.0, period / 2.0);
            assert!((t - restart).abs() < 1e-9, "{}: {t}", run.stem);
        }
    }
}

#[test]
fn each_run_s_provenance_binds_its_model_tables_logs_and_raw_result() {
    for run in &RUNS {
        let record: serde_json::Value =
            serde_json::from_str(run.provenance).expect("provenance JSON");
        assert_eq!(record["class"], "CDL.Reals.PID and CDL.Reals.PIDWithReset");
        assert_record(
            &record,
            run.model,
            run.source,
            TEMPLATE,
            &[
                "CDL.Reals.PID",
                "CDL.Reals.PIDWithReset",
                "CDL.Reals.Limiter",
                "CDL.Reals.IntegratorWithReset",
                "CDL.Reals.Derivative",
            ],
        );
        let simulated = if run.model == "PIDZeroErrorPilot" {
            format!("{}(framePeriod={})", run.model, run.row_period)
        } else {
            run.model.to_owned()
        };
        assert_eq!(record["simulated"], simulated);
        let end = run.start + run.row_period * run.rows as f64;
        let settings = record["settings"].as_str().expect("the settings");
        let span = format!(
            "{} to {end} s, output every {} s",
            run.start, run.row_period
        );
        assert!(settings.ends_with(&span), "{settings}");
        for solved in run.runs {
            assert_digest(
                &record,
                "canonical_sha256",
                solved.tolerance,
                solved.canonical,
            );
            assert_digest(&record, "run_log_sha256", solved.tolerance, solved.log);
            // The tolerance that the simulation read from its settings file, which has 1e-06 for 1e-6.
            let exponent = solved.tolerance.trim_start_matches("1e-");
            let read = format!("1e-{exponent:0>2}");
            let settings = [
                ("@PILOT@", run.model),
                ("@START@", &format!("{:?}", run.start)),
                ("@STOP@", &format!("{end:?}")),
                ("@FRAMES@", &run.rows.to_string()),
                ("@TOLERANCE@", solved.tolerance),
                ("@READ@", &read),
            ];
            assert_whole_log(solved.log, WHOLE_LOG, &settings);
        }
        assert_digest(&record, "raw_sha256", "1e-12", run.raw);
        assert_eq!(record["raw"], format!("{}.tol-1e-12.raw.csv", run.stem));
        for key in ["canonical_sha256", "run_log_sha256", "raw_sha256"] {
            let digests = record[key].as_object().expect("digests per tolerance");
            assert_eq!(digests.len(), run.runs.len(), "{} {key}", run.stem);
        }
        // The pilot declares both controllers with the parameters this file gives the engine.
        let source: String = run.source.split_whitespace().collect();
        let declared = source.matches("Buildings.Controls.OBC.CDL.Reals.").count();
        assert_eq!(declared, 2, "{}", run.stem);
        for instance in run.instances {
            let declaration = format!("Buildings.Controls.OBC.CDL.{}", instance.declaration);
            assert!(source.contains(&declaration), "{declaration}");
        }
    }
}
