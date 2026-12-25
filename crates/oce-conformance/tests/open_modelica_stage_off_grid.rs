//! `CDL.Integers.Stage` with a `holdDuration` that is not a whole number of frames against
//! OpenModelica 1.27.1 running the pinned `Stage.mo` (issues #874 and #883).
//!
//! Two pilots (`tools/openmodelica-event-reference/events/`, `regenerate.sh ... stage-off-grid`):
//!
//! - `StageOffGridPilot`: thirty 1 s frames, holds of 0.3, 0.5, 1.5 and 2.5 s, over traces that
//!   cross thresholds, sit in a hysteresis band and reach and leave the top stage, at `n` = 2, 4
//!   and 8, with `h` at both validated bounds (`0.001 / n` and `0.5 / n`), the counterexample and
//!   the late expiry of `docs/design/stage-settled-state.md` section 2.3, and a start below `-h`
//!   at `holdDuration = 0`, 1.5 s and 2 s (the last a whole number of frames, as a control).
//! - `StageTenthFramePilot`: two hundred 0.1 s frames, holds of one, three and ten frames, where
//!   `time + holdDuration` need not be a frame instant in `f64`. The engine ends each of those
//!   holds at the frame it names all the same, by the dwell-expiry rule of issue #883
//!   (`docs/design/dwell-expiry-tolerance.md`), and equals OpenModelica on all nine runs on all
//!   three clocks.
//!
//! **How the input is held.** `u` changes at a frame instant and is constant until the next. As
//! in `open_modelica_stage.rs` each trace drives every `Stage` twice, from a variable set inside
//! the frame's own sample event (`<trace>_s<hold>`) and from a held table (`<trace>_t<hold>`).
//! The two copies agree at every frame of every run but at five cells of the 0.1 s pilot
//! ([`TABLE_DRIVE_PARTS`]), where a rounding puts the end of a hold just before the table's
//! change. The engine is compared with the sample-driven copy. Between two frames OpenModelica goes
//! on evaluating `time >= pre(tNext)` on the held value: it fires the `when` at the hold's end
//! wherever that falls. `<stem>.firings.csv` lists every firing of each sample-driven copy with its
//! instant, read off the protected `tNext` (`canonicalize.py`). The frame comparison keeps the last
//! row within 1e-6 s of the frame.
//!
//! **The engine** runs the same block with the same parameters through the facade, one
//! evaluation at each frame. `<stem>.engine.csv` is its output over every run, written by this
//! file: run `OCE_BLESS_STAGE_OFF_GRID=1 cargo nextest run -p oce-conformance --test conformance
//! -E 'test(open_modelica_stage_off_grid)'` to rewrite both tables from the engine, then run
//! again without the variable. A rewrite that moves a column moves the pinned differing frames
//! too. At 0.1 s frames the engine is run on three clocks, because the frame instant itself
//! differs in the last place between them: the table's instants (`k / 10`, the decimal a host
//! would read), `k * 0.1`, and 0.1 added `k` times.
//!
//! **This file is an oracle for** what OpenModelica does with the pinned class on these inputs,
//! at the frames and between them, and for where the engine's frame-sampled output equals it.
//! **It is not an oracle for** which of the two is right when they differ: by the owner's ruling
//! of 2026-12-02 on issue #874 a hold that is not a multiple of the frame period is accepted as
//! frame sampling, with the limit as the owner adopted it on 2026-12-04 with the expiry rule of
//! issue #883: "The engine never changes stage sooner than `holdDuration`, less the expiry
//! tolerance, after its own last change [...]. Against a Modelica tool, a hold that is not a
//! multiple of the frame period gives a different firing sequence; no bound on how far apart
//! the two are is claimed". The engine tables are those of the settled-state rule of issue #874
//! (`docs/design/stage-settled-state.md`), which resolved `DVG-000015` on the on-grid runs of
//! `StagePilot`, and of the dwell-expiry rule of issue #883, which resolved `DVG-000017` on the
//! 0.1 s runs. What the ruling rests on is tested in `open_modelica_stage_hold_claim.rs`, with
//! the equations that explain each difference, and the engine equals those equations evaluated
//! by the settled-state rule on every run and clock.
//!
//! **The register.** Every run that differs is registered, under the entry of its cause
//! ([`Expect::Registered`] rows; [`Expect`] has no other way to differ). The 17 runs on 1 s frames
//! that differ, every one at a hold of 0.3, 1.5 or 2.5 s, are `DVG-000016`, an accepted and
//! documented limit registered open after issue #874's build re-blessed these tables.
//! `registered_runs_name_exactly_the_open_entries_this_file_compares` holds the rows to the
//! register both ways, a row under `DVG-000016` to a hold off the frame grid, and the entry's
//! evidence to the tables it binds.
//!
//! The six runs on 0.1 s frames that differed under the exact comparison `t >= tNext` (each at
//! a hold of one or three frames, by `f64` clock arithmetic alone) were `DVG-000017`, resolved
//! by issue #883's build: the register keeps the engine table it was registered with, byte for
//! byte, as `stage_tenth_frame.exact_expiry.engine.csv`, and
//! `the_resolved_entry_keeps_the_table_of_the_exact_expiry` holds it to the frames where it
//! parted from OpenModelica.
//!
//! This file is in the `conformance` binary, which no per-PR job runs (nightly
//! `release-gate.yml` and `gate.sh full`).

use std::collections::{BTreeMap, BTreeSet};

use oce_api::{Engine, Value};
use oce_conformance::CombiTimeTable;

use crate::block_harness::{BlockCase, I, Param, ParamValue, Port, R, build_cxf, case};
use crate::known_divergence;
use crate::open_modelica_event_triggers::{IMAGE, columns, sha256, vendored_source};
use crate::open_modelica_stage::stage_load_warnings;

const TEMPLATE: &[u8] = include_bytes!(
    "../../../tools/openmodelica-event-reference/events/simulate_stage_off_grid.mos"
);
/// `canonicalize.py` takes a row within this many seconds of a frame instant as the frame's.
pub(crate) const WINDOW: f64 = 1e-6;
/// The accepted limit of issue #874: with a hold that is not a multiple of the frame period the
/// engine fires on another sequence than OpenModelica.
const OFF_GRID_HOLD: &str = "DVG-000016";
/// How the engine's output must relate to OpenModelica's over one run, on the table's clock.
/// There is no way to differ outside a registered entry.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Expect {
    /// Equal at every frame.
    Equal,
    /// A registered known divergence, open: different at exactly the frames of these inclusive
    /// ranges.
    Registered(&'static str, &'static [(usize, usize)]),
}

/// The clock the engine's frames are stamped with.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Clock {
    /// The canonical table's frame instants, `k / rate` as the nearest `f64`.
    Table,
    /// `k * 0.1`.
    Product,
    /// 0.1 added `k` times.
    Sum,
}

impl Clock {
    /// The suffix of this clock's columns in the engine table.
    pub(crate) fn suffix(self) -> &'static str {
        match self {
            Clock::Table => "",
            Clock::Product => "_product",
            Clock::Sum => "_sum",
        }
    }
}

/// One `Stage` of a pilot: its hold as written in the pilot, and the expectation.
pub(crate) struct Run {
    pub(crate) hold: &'static str,
    pub(crate) expect: Expect,
}

impl Run {
    /// The hold in seconds.
    pub(crate) fn seconds(&self) -> f64 {
        self.hold.parse().expect("a hold")
    }

    /// The hold in tenths of a second, two digits: the instance and column suffix.
    pub(crate) fn tag(&self) -> String {
        format!("{:02}", self.tenths())
    }

    /// The hold in tenths of a second; every hold of the two pilots is a whole number of them.
    pub(crate) fn tenths(&self) -> u32 {
        let tenths = (self.seconds() * 10.0).round();
        assert!(
            (tenths / 10.0 - self.seconds()).abs() < 1e-12,
            "{}",
            self.hold
        );
        tenths as u32
    }

    /// Whether the hold is a whole number of frames at `rate` frames per second (1 or 10),
    /// counted in tenths of a second, so exactly.
    pub(crate) fn on_the_frame_grid(&self, rate: usize) -> bool {
        assert!(rate == 1 || rate == 10, "{rate}");
        self.tenths().is_multiple_of(10 / rate as u32)
    }
}

/// One input trace and the `Stage` parameters every run of it shares.
pub(crate) struct Trace {
    pub(crate) stem: &'static str,
    pub(crate) instance: &'static str,
    pub(crate) n: i64,
    /// `h` as written in the pilot, or `None` for the class default `0.02 / n`.
    pub(crate) h: Option<&'static str>,
    pub(crate) pre_y_start: i64,
    pub(crate) runs: Vec<Run>,
}

impl Trace {
    /// The hysteresis as a number.
    pub(crate) fn hysteresis(&self) -> f64 {
        match self.h {
            Some(h) => h.parse().expect("h"),
            None => 0.02 / self.n as f64,
        }
    }

    /// The engine case of one run: the pilot's parameters, `h` only where the pilot sets it.
    fn case(&self, pilot: &Pilot, run: &Run) -> BlockCase {
        const U: Port = Port { name: "u", kind: R };
        const Y: Port = Port { name: "y", kind: I };
        let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        let mut params = vec![
            Param {
                name: "n",
                value: ParamValue::Integer(leak(self.n.to_string())),
            },
            Param {
                name: "holdDuration",
                value: ParamValue::Real(run.hold),
            },
            Param {
                name: "pre_y_start",
                value: ParamValue::Integer(leak(self.pre_y_start.to_string())),
            },
        ];
        if let Some(h) = self.h {
            params.push(Param {
                name: "h",
                value: ParamValue::Real(h),
            });
        }
        case(
            leak(format!(
                "openmodelica_integers_{}_{}_hold_{}",
                pilot.stem,
                self.stem,
                run.tag()
            )),
            "CDL.Integers.Stage",
            "external",
            &[U],
            Vec::leak(params),
            &[Y],
        )
    }
}

/// One pilot: its committed files, its frames and its traces.
pub(crate) struct Pilot {
    pub(crate) name: &'static str,
    pub(crate) stem: &'static str,
    pub(crate) frames: usize,
    /// Frames per second: 1 or 10.
    pub(crate) rate: usize,
    pub(crate) clocks: &'static [Clock],
    pub(crate) canonical: &'static str,
    firings: &'static str,
    engine: &'static str,
    provenance: &'static str,
    raw: &'static [u8],
    run_log: &'static str,
    source: &'static str,
    pub(crate) traces: Vec<Trace>,
}

macro_rules! pilot {
    ($name:literal, $stem:literal, $frames:literal, $rate:literal, $clocks:expr, $traces:expr) => {
        Pilot {
            name: $name,
            stem: $stem,
            frames: $frames,
            rate: $rate,
            clocks: $clocks,
            canonical: include_str!(concat!(
                "fixtures/open_modelica/integers_stage/",
                $stem,
                ".canonical.csv"
            )),
            firings: include_str!(concat!(
                "fixtures/open_modelica/integers_stage/",
                $stem,
                ".firings.csv"
            )),
            engine: include_str!(concat!(
                "fixtures/open_modelica/integers_stage/",
                $stem,
                ".engine.csv"
            )),
            provenance: include_str!(concat!(
                "fixtures/open_modelica/integers_stage/",
                $stem,
                ".provenance.json"
            )),
            raw: include_bytes!(concat!(
                "fixtures/open_modelica/integers_stage/",
                $stem,
                ".raw.csv"
            )),
            run_log: include_str!(concat!(
                "fixtures/open_modelica/integers_stage/",
                $stem,
                ".run.log"
            )),
            source: include_str!(concat!(
                "../../../tools/openmodelica-event-reference/events/",
                $name,
                ".mo"
            )),
            traces: $traces,
        }
    };
}

fn trace(
    stem: &'static str,
    instance: &'static str,
    (n, h, pre_y_start): (i64, Option<&'static str>, i64),
    runs: &[(&'static str, Expect)],
) -> Trace {
    Trace {
        stem,
        instance,
        n,
        h,
        pre_y_start,
        runs: runs
            .iter()
            .map(|(hold, expect)| Run {
                hold,
                expect: *expect,
            })
            .collect(),
    }
}

/// The two pilots: thirty 1 s frames, then two hundred 0.1 s frames.
#[rustfmt::skip]
pub(crate) fn pilots() -> [Pilot; 2] {
    use Expect::{Equal, Registered};
    [
        pilot!("StageOffGridPilot", "stage_off_grid", 30, 1, &[Clock::Table], vec![
            trace("cross", "cross", (2, None, 0), &[
                ("0.3", Registered(OFF_GRID_HOLD, &[(5, 5), (10, 10), (19, 19), (23, 23), (25, 25)])),
                ("0.5", Equal),
                ("1.5", Registered(OFF_GRID_HOLD, &[(3, 3), (16, 16), (18, 19), (24, 25)])),
                ("2.5", Registered(OFF_GRID_HOLD, &[(3, 5), (14, 14), (17, 20), (22, 23)])),
            ]),
            trace("ramp", "ramp", (4, None, 0), &[
                ("0.3", Registered(OFF_GRID_HOLD, &[(13, 13), (24, 24), (27, 27), (29, 29)])),
                ("0.5", Equal),
                ("1.5", Registered(OFF_GRID_HOLD, &[(3, 3), (23, 24), (27, 27)])),
                ("2.5", Registered(OFF_GRID_HOLD, &[(3, 5), (8, 8), (13, 14), (16, 18), (24, 29)])),
            ]),
            trace("counterexample", "counterexample", (2, None, 0), &[
                ("0.3", Registered(OFF_GRID_HOLD, &[(2, 2), (5, 5), (8, 8), (10, 10), (18, 18), (21, 21), (24, 24), (26, 26), (28, 28)])),
            ]),
            trace("late_expiry", "lateExpiry", (2, None, 0), &[
                ("2.5", Registered(OFF_GRID_HOLD, &[(3, 4), (6, 7), (9, 9), (18, 20), (22, 22), (25, 25)])),
            ]),
            trace("top_stage", "topStage", (2, None, 0), &[
                ("0.3", Registered(OFF_GRID_HOLD, &[(11, 11), (27, 27)])),
                ("0.5", Equal),
                ("1.5", Registered(OFF_GRID_HOLD, &[(27, 27)])),
                ("2.5", Registered(OFF_GRID_HOLD, &[(12, 12), (20, 20), (23, 23), (27, 27)])),
            ]),
            trace("h_low", "hLow", (2, Some("0.0005"), 0), &[
                ("0.5", Equal),
                ("1.5", Registered(OFF_GRID_HOLD, &[(7, 7), (14, 14), (16, 16), (22, 22), (24, 24), (28, 28)])),
            ]),
            trace("h_high", "hHigh", (2, Some("0.25"), 0), &[
                ("0.5", Equal),
                ("1.5", Registered(OFF_GRID_HOLD, &[(4, 4), (19, 20), (24, 24)])),
            ]),
            trace("eight", "eight", (8, None, 0), &[
                ("0.3", Registered(OFF_GRID_HOLD, &[(21, 21), (26, 26)])),
                ("0.5", Equal),
                ("1.5", Registered(OFF_GRID_HOLD, &[(2, 4), (8, 8), (14, 16), (20, 22), (26, 28)])),
                ("2.5", Registered(OFF_GRID_HOLD, &[(3, 9), (12, 12), (20, 27)])),
            ]),
            trace("start_low", "startLow", (2, None, 1), &[
                ("0.0", Equal),
                ("1.5", Registered(OFF_GRID_HOLD, &[(2, 2), (4, 4), (8, 8), (10, 10), (15, 16), (18, 18), (24, 24), (29, 29)])),
                ("2.0", Equal),
            ]),
        ]),
        // Every hold here is one, three or ten frames, on the grid, and the engine ends each at
        // the frame it names (the dwell-expiry rule of issue #883). Under the exact comparison
        // six of these runs differed by `f64` clock arithmetic: `DVG-000017`, resolved, whose
        // frames `open_modelica_stage_exact_expiry.rs` keeps.
        pilot!("StageTenthFramePilot", "stage_tenth_frame", 200, 10,
            &[Clock::Table, Clock::Product, Clock::Sum], vec![
            trace("cycle", "cycle", (8, None, 0), &[("0.1", Equal), ("0.3", Equal), ("1.0", Equal)]),
            trace("alternate", "alternate", (2, None, 0), &[("0.1", Equal), ("0.3", Equal), ("1.0", Equal)]),
            trace("top_stage", "topStage", (2, None, 0), &[("0.1", Equal), ("0.3", Equal), ("1.0", Equal)]),
        ]),
    ]
}

/// One firing of the `when` in OpenModelica: its instant, and `u`, `y` and `tNext` after it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Firing {
    pub(crate) time: f64,
    pub(crate) u: f64,
    pub(crate) y: f64,
    pub(crate) t_next: f64,
}

fn csv_rows(text: &str, header: &str) -> Vec<Vec<String>> {
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(header));
    lines
        .map(|line| line.split(',').map(str::to_owned).collect())
        .collect()
}

impl Pilot {
    /// This pilot with another committed engine table in place of its own.
    pub(crate) fn with_engine_table(self, engine: &'static str) -> Pilot {
        Pilot { engine, ..self }
    }

    /// The canonical table as named columns, a value per frame.
    pub(crate) fn reference(&self) -> BTreeMap<String, Vec<f64>> {
        let table = CombiTimeTable::parse(self.canonical).expect("the canonical table");
        let (names, rows) = columns(&table);
        assert_eq!(rows.len(), self.frames);
        let named: BTreeMap<String, Vec<f64>> = names
            .iter()
            .enumerate()
            .map(|(index, name)| (name.clone(), rows.iter().map(|row| row[index]).collect()))
            .collect();
        assert_eq!(named.len(), names.len(), "column names are distinct");
        for (k, time) in named["time"].iter().enumerate() {
            assert_eq!(*time, k as f64 / self.rate as f64, "frame {k}");
        }
        named
    }

    /// Every firing of each sample-driven instance, by column name, in time order.
    pub(crate) fn firings(&self) -> BTreeMap<String, Vec<Firing>> {
        let mut firings: BTreeMap<String, Vec<Firing>> = BTreeMap::new();
        for row in csv_rows(self.firings, "column,time,u,y,t_next") {
            let number = |index: usize| -> f64 { row[index].parse().expect("a number") };
            firings.entry(row[0].clone()).or_default().push(Firing {
                time: number(1),
                u: number(2),
                y: number(3),
                t_next: number(4),
            });
        }
        for list in firings.values() {
            assert!(list.windows(2).all(|pair| pair[0].time < pair[1].time));
        }
        firings
    }

    /// `<stem>.engine.csv`: `time`, then `<trace>_e<hold><clock>` per run and clock.
    pub(crate) fn recorded_engine(&self) -> BTreeMap<String, Vec<f64>> {
        let mut lines = self.engine.lines();
        let names: Vec<&str> = lines.next().expect("a header").split(',').collect();
        let rows: Vec<Vec<f64>> = lines
            .map(|line| {
                line.split(',')
                    .map(|field| field.parse().expect("a number"))
                    .collect()
            })
            .collect();
        assert_eq!(rows.len(), self.frames);
        names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    (*name).to_owned(),
                    rows.iter().map(|row| row[index]).collect(),
                )
            })
            .collect()
    }

    /// The frame instants on a clock.
    pub(crate) fn instants(&self, clock: Clock) -> Vec<f64> {
        match clock {
            Clock::Table => (0..self.frames)
                .map(|k| k as f64 / self.rate as f64)
                .collect(),
            Clock::Product => (0..self.frames).map(|k| k as f64 * 0.1).collect(),
            Clock::Sum => (0..self.frames)
                .scan(0.0, |time, _| {
                    let now = *time;
                    *time += 0.1;
                    Some(now)
                })
                .collect(),
        }
    }

    /// The engine's `y` at every frame of a run, loaded from the run's document and fed `u`.
    fn engine_outputs(&self, trace: &Trace, run: &Run, clock: Clock, u: &[f64]) -> Vec<f64> {
        let case = trace.case(self, run);
        let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
        let (report, _) = engine
            .load_cxf(build_cxf(&case).as_bytes())
            .unwrap_or_else(|error| panic!("{} loads: {error:?}", case.slug));
        let codes: Vec<&str> = report.warnings.iter().map(|d| d.code.as_str()).collect();
        assert_eq!(codes, stage_load_warnings(run.hold), "{}", case.slug);
        let point = format!("http://example.org#{}.u", case.slug);
        self.instants(clock)
            .iter()
            .zip(u)
            .map(|(time, value)| {
                let entries = [(point.as_str(), Value::Real(*value))];
                let frame = engine.prepare_frame(*time, &entries).expect("prepares");
                let done = engine.execute_frame(frame).expect("executes");
                let outputs = done.outputs();
                assert_eq!(outputs.len(), 1, "{outputs:?}");
                match &outputs[0].1 {
                    Value::Integer(y) => *y as f64,
                    other => panic!("{} at {time}: {other:?}", case.slug),
                }
            })
            .collect()
    }

    /// The engine table as the engine writes it.
    fn engine_table(&self) -> String {
        let reference = self.reference();
        let mut header = vec!["time".to_owned()];
        let mut outputs = Vec::new();
        for trace in &self.traces {
            let u = &reference[&format!("{}_u", trace.stem)];
            for run in &trace.runs {
                for clock in self.clocks {
                    header.push(engine_column(trace, run, *clock));
                    outputs.push(self.engine_outputs(trace, run, *clock, u));
                }
            }
        }
        let mut text = header.join(",");
        text.push('\n');
        for (k, time) in reference["time"].iter().enumerate() {
            text.push_str(&format!("{time:?}"));
            for run in &outputs {
                text.push_str(&format!(",{}", run[k]));
            }
            text.push('\n');
        }
        text
    }
}

/// The engine table's column of one run on one clock.
pub(crate) fn engine_column(trace: &Trace, run: &Run, clock: Clock) -> String {
    format!("{}_e{}{}", trace.stem, run.tag(), clock.suffix())
}

/// The frames at which two outputs differ.
pub(crate) fn differing_frames(a: &[f64], b: &[f64]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|k| a[*k] != b[*k]).collect()
}

pub(crate) fn expand(ranges: &[(usize, usize)]) -> Vec<usize> {
    assert!(ranges.windows(2).all(|pair| pair[0].1 + 1 < pair[1].0));
    ranges
        .iter()
        .flat_map(|(first, last)| *first..=*last)
        .collect()
}

/// The cells where the two copies of a run differ in OpenModelica 1.27.1: the table-driven
/// column, the frame, and the output of the sample-driven and of the table-driven copy.
///
/// All five are at a hold of one 0.1 s frame, and the cause is `f64` rounding. The holds end at
/// a running sum of 0.1, which is 0.7999999999999999 at frame 8 (frames 8 to 11 of `alternate`)
/// and 7.799999999999988 at frame 78 (`top_stage`), while the table changes at `k / 10`. The two
/// are different instants, so the hold ends on the value from before the change, and the hold it
/// starts carries that output past the frame. OpenModelica 1.27.1 takes the two events as the
/// numbers say; 1.25.1 found the end of a hold up to 2.2e-7 s late, after the change, and its
/// copies agreed (`stage_tenth_frame.omc-1.25.1.canonical.csv`). The sample-driven copy sets `u`
/// inside the event that ends the hold, so no rounding separates them.
const TABLE_DRIVE_PARTS: [(&str, usize, f64, f64); 5] = [
    ("alternate_t01", 8, 1.0, 2.0),
    ("alternate_t01", 9, 2.0, 1.0),
    ("alternate_t01", 10, 1.0, 2.0),
    ("alternate_t01", 11, 2.0, 1.0),
    ("top_stage_t01", 78, 1.0, 2.0),
];

#[test]
fn openmodelica_gives_one_output_whichever_way_the_input_is_driven_but_at_five_rounded_holds() {
    let mut parted = Vec::new();
    for pilot in pilots() {
        let reference = pilot.reference();
        let mut runs = 0;
        for trace in &pilot.traces {
            for run in &trace.runs {
                let label = format!("{} {} hold {}", pilot.stem, trace.stem, run.hold);
                let sample = &reference[&format!("{}_s{}", trace.stem, run.tag())];
                let table = &reference[&format!("{}_t{}", trace.stem, run.tag())];
                assert!(
                    sample
                        .iter()
                        .all(|y| y.fract() == 0.0 && (0.0..=trace.n as f64).contains(y)),
                    "{label}: {sample:?}"
                );
                parted.extend(differing_frames(sample, table).into_iter().map(|k| {
                    let column = format!("{}_t{}", trace.stem, run.tag());
                    (pilot.stem, column, k, sample[k], table[k])
                }));
                runs += 1;
            }
            let u = &reference[&format!("{}_u", trace.stem)];
            assert!(u.iter().all(|value| value.is_finite()), "{}", trace.stem);
        }
        // time, then per trace its u and two columns per run.
        assert_eq!(reference.len(), 1 + pilot.traces.len() + 2 * runs);
        assert_eq!(runs, if pilot.rate == 1 { 25 } else { 9 });
    }
    let pinned = TABLE_DRIVE_PARTS
        .map(|(column, k, s, t)| ("stage_tenth_frame", column.to_owned(), k, s, t));
    assert_eq!(parted, pinned);
}

#[test]
fn the_engine_tables_are_what_the_engine_writes() {
    for pilot in pilots() {
        let table = pilot.engine_table();
        if std::env::var_os("OCE_BLESS_STAGE_OFF_GRID").is_some() {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/open_modelica/integers_stage")
                .join(format!("{}.engine.csv", pilot.stem));
            std::fs::write(path, &table).expect("bless");
            continue;
        }
        assert_eq!(
            table, pilot.engine,
            "{}: the engine table moved",
            pilot.stem
        );
    }
}

#[test]
fn the_engine_equals_openmodelica_or_differs_at_exactly_the_pinned_frames() {
    let mut equal = Vec::new();
    for pilot in pilots() {
        let reference = pilot.reference();
        let recorded = pilot.recorded_engine();
        for trace in &pilot.traces {
            let u = &reference[&format!("{}_u", trace.stem)];
            for run in &trace.runs {
                let label = format!("{} {} hold {}", pilot.stem, trace.stem, run.hold);
                let openmodelica = &reference[&format!("{}_s{}", trace.stem, run.tag())];
                // The engine's output is the committed table's (held as text too, by
                // `the_engine_tables_are_what_the_engine_writes`), and a second run repeats it.
                let engine = pilot.engine_outputs(trace, run, Clock::Table, u);
                assert_eq!(
                    engine,
                    recorded[&engine_column(trace, run, Clock::Table)],
                    "{label}"
                );
                assert_eq!(
                    engine,
                    pilot.engine_outputs(trace, run, Clock::Table, u),
                    "{label}"
                );
                let frames = differing_frames(&engine, openmodelica);
                match run.expect {
                    Expect::Equal => {
                        assert_eq!(&engine, openmodelica, "{label}");
                        equal.push(label);
                    }
                    Expect::Registered(_, ranges) => {
                        assert!(!ranges.is_empty(), "{label}");
                        assert_eq!(
                            frames,
                            expand(ranges),
                            "{label}: {engine:?} against {openmodelica:?}"
                        );
                    }
                }
            }
        }
        let clocks = pilot.clocks.len();
        let runs: usize = pilot.traces.iter().map(|trace| trace.runs.len()).sum();
        assert_eq!(recorded.len(), 1 + runs * clocks, "{}", pilot.stem);
    }
    // Of the 34 runs the engine equals OpenModelica at every frame on seventeen: the six at a
    // 0.5 s hold on 1 s frames (every frame is at or after the hold's end, and the tool's firings
    // between frames do not move `y` on these traces), the start below `-h` at
    // `holdDuration = 0` (neither stages) and at a hold of two frames, and all nine runs at
    // 0.1 s frames, on the table's clock. Under the exact expiry comparison it was eleven (the
    // nine less the six of `DVG-000017`); before the settled-state rule of issue #874, five: the
    // 0.5 s holds then followed the zero hold's latch.
    assert_eq!(
        equal,
        [
            "stage_off_grid cross hold 0.5",
            "stage_off_grid ramp hold 0.5",
            "stage_off_grid top_stage hold 0.5",
            "stage_off_grid h_low hold 0.5",
            "stage_off_grid h_high hold 0.5",
            "stage_off_grid eight hold 0.5",
            "stage_off_grid start_low hold 0.0",
            "stage_off_grid start_low hold 2.0",
            "stage_tenth_frame cycle hold 0.1",
            "stage_tenth_frame cycle hold 0.3",
            "stage_tenth_frame cycle hold 1.0",
            "stage_tenth_frame alternate hold 0.1",
            "stage_tenth_frame alternate hold 0.3",
            "stage_tenth_frame alternate hold 1.0",
            "stage_tenth_frame top_stage hold 0.1",
            "stage_tenth_frame top_stage hold 0.3",
            "stage_tenth_frame top_stage hold 1.0",
        ]
    );
}

/// At 0.1 s frames the engine equals OpenModelica at every frame of all nine runs on each of
/// the three clocks: the instants a host would read (`k / 10`), `k * 0.1`, and 0.1 added `k`
/// times, which differ from each other in the last place and none of which holds every instant
/// exactly. Under the exact comparison the ten-frame holds alone differed at 281 frames on the
/// summed clock and 11 on the product.
#[test]
fn at_tenth_second_frames_the_engine_equals_openmodelica_on_every_clock() {
    let [_, tenth] = pilots();
    let reference = tenth.reference();
    let recorded = tenth.recorded_engine();
    let mut compared = 0;
    for trace in &tenth.traces {
        let u = &reference[&format!("{}_u", trace.stem)];
        for run in &trace.runs {
            let openmodelica = &reference[&format!("{}_s{}", trace.stem, run.tag())];
            for clock in tenth.clocks {
                let label = format!("{} hold {} {clock:?}", trace.stem, run.hold);
                let engine = tenth.engine_outputs(trace, run, *clock, u);
                assert_eq!(
                    engine,
                    recorded[&engine_column(trace, run, *clock)],
                    "{label}"
                );
                assert_eq!(&engine, openmodelica, "{label}");
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 27);
    // The three clocks are three clocks: they differ at most frames.
    let (table, product, sum) = (
        tenth.instants(Clock::Table),
        tenth.instants(Clock::Product),
        tenth.instants(Clock::Sum),
    );
    assert!(differing_frames(&table, &product).len() > 10);
    assert!(differing_frames(&table, &sum).len() > 100);
}

/// The `Registered` runs track the register, through the check `open_modelica_stage.rs` and
/// `open_modelica_pulse_events.rs` use too: every id a run names is an open entry compared here,
/// and every open entry compared here has runs. A run that differs can only be registered
/// ([`Expect`]), and it is under the entry of its cause: `DVG-000016`, a hold off its pilot's
/// frame grid (`open_modelica_stage_hold_claim.rs` shows that it is the whole cause).
/// `DVG-000016` binds the four committed tables by digest. No run on the frame grid differs:
/// `DVG-000017`, which held the six that did at 0.1 s frames, is resolved (below).
#[test]
fn registered_runs_name_exactly_the_open_entries_this_file_compares() {
    const HERE: &str = "crates/oce-conformance/tests/open_modelica_stage_off_grid.rs";
    const TABLES: &str = "crates/oce-conformance/tests/fixtures/open_modelica/integers_stage";
    let mut named = BTreeSet::new();
    let mut off_grid = Vec::new();
    let (mut engine, mut canonical) = (Vec::new(), Vec::new());
    for pilot in pilots() {
        for trace in &pilot.traces {
            for run in &trace.runs {
                let label = format!("{} {} hold {}", pilot.stem, trace.stem, run.hold);
                let on_the_grid = run.on_the_frame_grid(pilot.rate);
                let Expect::Registered(id, _) = run.expect else {
                    continue;
                };
                named.insert(id);
                match id {
                    OFF_GRID_HOLD => {
                        assert!(!on_the_grid, "{label}: under {id}, its hold on the grid");
                        off_grid.push(label);
                    }
                    other => panic!("{label}: {other} is not an entry this file compares"),
                }
            }
        }
        let path = |kind: &str| format!("{TABLES}/{}.{kind}.csv", pilot.stem);
        engine.push((path("engine"), sha256(pilot.engine.as_bytes())));
        canonical.push((path("canonical"), sha256(pilot.canonical.as_bytes())));
    }
    known_divergence::assert_rows_name_exactly_the_open_entries_compared_in(HERE, &named);
    assert_eq!(named, BTreeSet::from([OFF_GRID_HOLD]));
    // Every run that differs is on the 1 s pilot.
    assert_eq!(off_grid.len(), 17);
    assert!(
        off_grid
            .iter()
            .all(|run| run.starts_with("stage_off_grid "))
    );
    // The entry is open and binds the engine tables, then OpenModelica's: the register's order.
    engine.extend(canonical);
    let (state, evidence) = known_divergence::registered_evidence(OFF_GRID_HOLD);
    assert_eq!(state, known_divergence::reader::State::Open);
    assert_eq!(evidence, engine);
}

#[test]
fn each_run_s_provenance_binds_the_pilot_the_tables_and_the_vendored_class() {
    for pilot in pilots() {
        let record: serde_json::Value =
            serde_json::from_str(pilot.provenance).expect("provenance JSON");
        let field = |key: &str| record[key].as_str().expect(key).to_owned();
        for (key, value) in [
            ("class", "CDL.Integers.Stage"),
            ("omc", "OpenModelica 1.27.1"),
            ("image", IMAGE),
            ("architecture", "arm64"),
            (
                "buildings_commit",
                "a131864e4c4df22ebcd52bb8da439de0087ac365",
            ),
            ("buildings_tree", "a2f4b04c59bdaac9c3fb64a7cda8c532a5fcae09"),
            ("msl_commit", "7a4bf7de77a3986e8eb1e88cbb515d646f78f834"),
            ("msl_tree", "43d7d8fc1a991358e9e5e91976e27cdc4280173f"),
            (
                "class_source",
                "Buildings/Controls/OBC/CDL/Integers/Stage.mo",
            ),
        ] {
            assert_eq!(field(key), value, "{key}");
        }
        assert_eq!(
            field("pilot"),
            format!(
                "tools/openmodelica-event-reference/events/{}.mo",
                pilot.name
            )
        );
        assert_eq!(field("raw"), format!("{}.raw.csv", pilot.stem));
        assert_eq!(field("pilot_sha256"), sha256(pilot.source.as_bytes()));
        assert_eq!(field("simulate_template_sha256"), sha256(TEMPLATE));
        assert_eq!(field("raw_sha256"), sha256(pilot.raw));
        assert_eq!(
            field("canonical_sha256"),
            sha256(pilot.canonical.as_bytes())
        );
        assert_eq!(field("firings_sha256"), sha256(pilot.firings.as_bytes()));
        // The class OpenModelica simulated is the vendored copy, byte for byte.
        assert_eq!(
            field("class_source_sha256"),
            sha256(vendored_source("CDL.Integers.Stage"))
        );
        assert!(
            pilot
                .run_log
                .contains("The simulation finished successfully.")
        );
        // The pilot declares each instance with the parameters this file gives the engine,
        // and samples at the frame period.
        let mut declared = 0;
        for trace in &pilot.traces {
            for run in &trace.runs {
                for source in ["S", "T"] {
                    let h = trace.h.map(|h| format!(", h={h}")).unwrap_or_default();
                    let pre = match trace.pre_y_start {
                        0 => String::new(),
                        start => format!(", pre_y_start={start}"),
                    };
                    let declaration = format!(
                        "Buildings.Controls.OBC.CDL.Integers.Stage {}{source}{}(n={}, holdDuration={}{h}{pre});",
                        trace.instance,
                        run.tag(),
                        trace.n,
                        run.hold
                    );
                    assert!(pilot.source.contains(&declaration), "{declaration}");
                    declared += 1;
                }
            }
        }
        let declarations = pilot
            .source
            .matches("  Buildings.Controls.OBC.CDL.Integers.Stage ")
            .count();
        assert_eq!(declarations, declared);
        let period = if pilot.rate == 1 { "1.0" } else { "0.1" };
        assert!(
            pilot
                .source
                .contains(&format!("when sample({period}, {period}) then"))
        );
    }
}
