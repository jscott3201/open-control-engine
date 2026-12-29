//! The limit on the last time stamp of an Integer or Logical `TimeTable`: smaller than `period`,
//! with the time stamp as `timeScale` scales it (issue #1402).
//!
//! The engine differs from the source here on purpose. `Integers/Sources/TimeTable.mo` asserts at
//! lines 106 to 108 that `period` exceeds `table[1,end]`, the last **output** of the **first** row,
//! under a message about the last time stamp, and it leaves out `timeScale`. `Logical/Sources/
//! TimeTable.mo` holds an instance of the Integers block and gets the assert through it. The entry
//! `TABLE-PERIOD` in `docs/design/cdl-semantics-audit.md` records the difference, and issue #1402
//! holds the OpenModelica run of the four Integers models below.
//!
//! | Model | Source | Engine |
//! | --- | --- | --- |
//! | Control | accepted | loads |
//! | Last time stamp beyond the period | accepted | refused |
//! | Valid table whose first row ends in a value as large as the period | refused | loads |
//! | Hours beyond the period | accepted | refused |
//!
//! An output of a Logical table is 0 or 1, so the value 100 of the third model has no Logical
//! form. The source refuses the like of it at a period of 1 s or less, so the Logical model has a
//! period of 0.5 s. The source's results for the Logical models follow from its text; the run on
//! the issue has the Integers class only.
//!
//! Each refusal is checked at a load and at a change on a stopped engine that leads to the same
//! table, by the period, by the last time stamp and by `timeScale`.

use crate::parameter_documents::{
    Param, document, load, loaded, outputs, param, source, typed, value,
};

use oce_api::{DiagCode, Diagnostic, Engine, OcError, Value};

const INTEGERS: &str = "CDL.Integers.Sources.TimeTable";
const LOGICAL: &str = "CDL.Logical.Sources.TimeTable";
const BLOCK: &str = "http://example.org#S.blk";

/// `Buildings.Controls.OBC.CDL.Constants.small`.
const SMALL: f64 = 1e-37;

/// A table of two rows that starts at time 0, with one output column.
#[derive(Clone, Copy, Debug)]
struct Table {
    class: &'static str,
    /// The output of each row.
    levels: [f64; 2],
    /// The second time stamp, as written.
    last: f64,
    time_scale: f64,
    period: f64,
}

impl Table {
    fn file(self) -> String {
        let real = |name: &str, number: f64| -> Param {
            value(name, &typed(&format!("{number:e}"), "double"))
        };
        let output = if self.class == LOGICAL {
            "Boolean"
        } else {
            "Integer"
        };
        let mut shape = source(self.class, output);
        shape.output.0 = "y_1";
        let params = [
            real("table_1_1", 0.0),
            real("table_1_2", self.levels[0]),
            real("table_2_1", self.last),
            real("table_2_2", self.levels[1]),
            real("timeScale", self.time_scale),
            real("period", self.period),
        ];
        document(&shape, &params, &[])
    }

    /// What the assert of the source says as written: `period - table[1,end] > small`.
    fn source_accepts(self) -> bool {
        self.period - self.levels[0] > SMALL
    }

    /// What its message asks for: `period - timeScale*table[end,1] > small`.
    fn corrected_source_accepts(self) -> bool {
        self.period - self.time_scale * self.last > SMALL
    }

    fn row(self, row: usize) -> Value {
        let level = self.levels[row];
        if self.class == LOGICAL {
            Value::Boolean(level == 1.0)
        } else {
            #[expect(clippy::cast_possible_truncation, reason = "whole and small")]
            Value::Integer(level as i64)
        }
    }

    /// Frames inside the first period and the second: each row, twice.
    fn assert_outputs(self, engine: &mut Engine) {
        let second = self.time_scale * self.last;
        let first_row = second / 2.0;
        let second_row = f64::midpoint(second, self.period);
        let times = [
            first_row,
            second_row,
            self.period + first_row,
            self.period + second_row,
        ];
        let rows = [self.row(0), self.row(1), self.row(0), self.row(1)];
        assert_eq!(outputs(engine, &times, None), rows, "{self:?} at {times:?}");
    }

    /// The tables that load and that one change turns into this one, with that change.
    fn one_change_away(self) -> [(Table, &'static str, f64); 3] {
        let from = |start: Table, name, to| {
            assert!(start.corrected_source_accepts(), "{start:?}");
            (start, name, to)
        };
        let period = 4.0 * self.period.max(self.time_scale * self.last);
        let last = self.last / 16.0;
        let time_scale = self.time_scale / 16.0;
        [
            from(Table { period, ..self }, "period", self.period),
            from(Table { last, ..self }, "table_2_1", self.last),
            from(Table { time_scale, ..self }, "timeScale", self.time_scale),
        ]
    }

    /// The one finding about the last time stamp, at a load and at each change that leads here.
    fn assert_refused(self) {
        let refused = load(&self.file()).err();
        let refused = refused.unwrap_or_else(|| panic!("{self:?} loads"));
        self.assert_finding(refused.diagnostics());
        for (start, name, to) in self.one_change_away() {
            let mut engine = stopped(start);
            let before = param(&engine, name);
            let changed = engine.set_param(&format!("{BLOCK}.{name}"), Value::Real(to));
            let Err(error @ OcError::ParamRange { .. }) = changed else {
                panic!("{self:?} by {name}: {changed:?}");
            };
            assert_eq!(error.diagnostics(), refused.diagnostics(), "by {name}");
            assert!(param(&engine, name).bit_eq(&before), "{name} is kept");
        }
    }

    fn assert_finding(self, findings: &[Diagnostic]) {
        let [finding] = findings else {
            panic!("{self:?}: {findings:?}");
        };
        assert_eq!(finding.code, DiagCode::ParameterOutOfRange);
        assert_eq!(finding.code.as_str(), "parameter-out-of-range");
        assert_eq!(finding.severity.as_str(), "error");
        assert_eq!(finding.subject.as_deref(), Some(BLOCK));
        assert_eq!(
            finding.message,
            format!(
                "last time stamp in table `table` on block `{}` must be smaller than `period`",
                self.class
            )
        );
    }

    /// Loads without a finding, and each change that leads here is accepted.
    fn assert_accepted(self) {
        let (report, _) = Engine::new()
            .load_cxf(self.file().as_bytes())
            .unwrap_or_else(|error| panic!("{self:?}: {error:?}"));
        assert_eq!(report.warnings, [], "{self:?}");
        for (start, name, to) in self.one_change_away() {
            let mut engine = stopped(start);
            engine
                .set_param(&format!("{BLOCK}.{name}"), Value::Real(to))
                .unwrap_or_else(|error| panic!("{self:?} by {name}: {error:?}"));
            assert!(engine.resume().expect("resumes").findings.is_empty());
            assert!(param(&engine, name).bit_eq(&Value::Real(to)));
        }
    }
}

fn stopped(table: Table) -> Engine {
    let mut engine = loaded(&table.file());
    engine.halt().expect("halts");
    engine
}

fn table(class: &'static str, levels: [f64; 2], last: f64, time_scale: f64, period: f64) -> Table {
    Table {
        class,
        levels,
        last,
        time_scale,
        period,
    }
}

/// The control of the run on the issue, at the times and with the outputs that it lists.
#[test]
fn a_table_that_ends_inside_its_period_loads_and_repeats() {
    let integers = table(INTEGERS, [1.0, 2.0], 10.0, 1.0, 50.0);
    let logical = table(LOGICAL, [1.0, 0.0], 10.0, 1.0, 50.0);
    for control in [integers, logical] {
        assert!(control.source_accepts() && control.corrected_source_accepts());
        control.assert_accepted();
        let ran = outputs(&mut loaded(&control.file()), &[5.0, 20.0, 55.0, 70.0], None);
        let rows = [
            control.row(0),
            control.row(1),
            control.row(0),
            control.row(1),
        ];
        assert_eq!(ran, rows, "{control:?}");
    }
}

/// The source accepts it, and never gives the output of the second row.
#[test]
fn a_last_time_stamp_beyond_the_period_is_refused() {
    for beyond in [
        table(INTEGERS, [1.0, 2.0], 100.0, 1.0, 50.0),
        table(LOGICAL, [1.0, 0.0], 100.0, 1.0, 50.0),
    ] {
        assert!(beyond.source_accepts() && !beyond.corrected_source_accepts());
        beyond.assert_refused();
    }
}

/// The source refuses it, because it compares the period with the first output.
#[test]
fn a_first_output_as_large_as_the_period_is_no_time_stamp() {
    for valid in [
        table(INTEGERS, [100.0, 2.0], 10.0, 1.0, 50.0),
        table(INTEGERS, [50.0, 2.0], 10.0, 1.0, 50.0),
        table(LOGICAL, [1.0, 0.0], 0.25, 1.0, 0.5),
        table(LOGICAL, [1.0, 0.0], 0.25, 1.0, 1.0),
    ] {
        assert!(!valid.source_accepts() && valid.corrected_source_accepts());
        valid.assert_accepted();
        valid.assert_outputs(&mut loaded(&valid.file()));
    }
}

/// 30 hours in a day. As written, 30 is smaller than 86400, so an assert with the index put right
/// and `timeScale` still left out would accept it too.
#[test]
fn a_time_stamp_in_hours_is_scaled_before_it_is_compared() {
    for beyond in [
        table(INTEGERS, [1.0, 2.0], 30.0, 3600.0, 86400.0),
        table(LOGICAL, [1.0, 0.0], 30.0, 3600.0, 86400.0),
    ] {
        assert!(beyond.source_accepts() && !beyond.corrected_source_accepts());
        assert!(beyond.period - beyond.last > SMALL);
        beyond.assert_refused();
    }
}

/// One rounding step below the period loads; the period itself and a step above it are refused.
/// The source with its assert put right, and its product rounded to `f64`, decides the same:
/// "smaller than" leaves equality out, and `small` decides nothing. The source as written accepts all
/// three at the periods of 50 s and 86400 s, which exceed the first output. `period` is at least 1e-6, and two different numbers of that size are
/// much further apart than 1e-37.
#[test]
fn the_period_itself_is_refused_and_the_number_below_it_loads() {
    for (class, levels) in [(INTEGERS, [1.0, 2.0]), (LOGICAL, [1.0, 0.0])] {
        // The last row is the smallest period that a table may have.
        for (at, time_scale, period) in [
            (50.0, 1.0, 50.0),
            (24.0, 3600.0, 86400.0),
            (1e-6, 1.0, 1e-6),
        ] {
            for (last, scaled, accepted) in [
                (f64::next_down(at), f64::next_down(period), true),
                (at, period, false),
                (f64::next_up(at), f64::next_up(period), false),
            ] {
                let edge = table(class, levels, last, time_scale, period);
                assert_eq!((last * time_scale).to_bits(), scaled.to_bits(), "{edge:?}");
                assert_eq!(edge.corrected_source_accepts(), accepted, "{edge:?}");
                if accepted {
                    edge.assert_accepted();
                } else {
                    edge.assert_refused();
                }
            }
        }
    }
}

/// The scaled time stamp is rounded before it is compared. The exact product of this one is below
/// the period and its `f64` is the period, so a check that fuses the product and the subtraction
/// would let it load.
#[test]
fn a_time_stamp_that_scales_to_the_period_by_rounding_is_refused() {
    let (last, time_scale, period) = (0.027_777_777_777_777_776_f64, 3600.0, 100.0);
    assert_eq!((last * time_scale).to_bits(), f64::to_bits(period));
    assert!(last.mul_add(-time_scale, period) > SMALL);
    for (class, levels) in [(INTEGERS, [1.0, 2.0]), (LOGICAL, [1.0, 0.0])] {
        table(class, levels, last, time_scale, period).assert_refused();
    }
}
