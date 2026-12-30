//! A `TimeTable` edited on a stopped engine (issues #1345, #1354 and #1370): each change is judged
//! as a load judges the table it leaves, and a whole new table is one call of `set_params`.
//!
//! A load compares the times after it has multiplied them by `timeScale`. Two times that differ
//! by a rounding step can become one number there, so a table whose times, as written, fall by
//! that step loads. No order of single changes may lead from such a table or to it; one call does.

use std::sync::Arc;

use oce_model::{EnumClassId, ModelGraph, ParamTable, Value};

use super::common::{advance, output_image};
use super::state_family_tests::model;
use crate::{Engine, OcError};

const REALS: &str = "CDL.Reals.Sources.TimeTable";
const LOGICAL: &str = "CDL.Logical.Sources.TimeTable";
const INTEGERS: &str = "CDL.Integers.Sources.TimeTable";
const CLASSES: [&str; 3] = [REALS, LOGICAL, INTEGERS];

const HOLD_LAST_POINT: u32 = 1;
const PERIODIC: u32 = 3;

/// 2^53, the largest magnitude of an output cell of an Integer table, and the Real above it.
const LIMIT: f64 = 9_007_199_254_740_992.0;
const ABOVE_LIMIT: f64 = 9_007_199_254_740_994.0;

/// The parameters of a table with one output column, by name.
type Edits = Vec<(String, Value)>;

fn extrapolation(ordinal: u32) -> Value {
    Value::Enum {
        class: EnumClassId::EXTRAPOLATION,
        ordinal,
    }
}

/// A table that ends its cycle at `end`: `period` is `end` for the two step tables, and the Real
/// table has no `period` and is periodic instead.
fn table(class: &str, times: &[f64], time_scale: f64, end: f64) -> Edits {
    let mut values = Vec::new();
    for (row, time) in times.iter().enumerate() {
        values.push((format!("table_{}_1", row + 1), Value::Real(*time)));
        let level = if row % 2 == 0 { 1.0 } else { 0.0 };
        values.push((format!("table_{}_2", row + 1), Value::Real(level)));
    }
    values.push(("timeScale".to_owned(), Value::Real(time_scale)));
    values.push(if class == REALS {
        ("extrapolation".to_owned(), extrapolation(PERIODIC))
    } else {
        ("period".to_owned(), Value::Real(end))
    });
    values
}

fn graph(class: &str, values: &Edits) -> ModelGraph {
    let values = values
        .iter()
        .map(|(name, value)| (Arc::from(name.as_str()), value.clone()));
    model(
        class,
        ParamTable {
            values: values.collect(),
        },
    )
}

/// A stopped engine that has run on `values`.
fn stopped(class: &str, values: &Edits) -> Engine {
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(graph(class, values), Some("urn:table"))
        .unwrap_or_else(|error| panic!("{class} {values:?}: {error:?}"));
    advance(&mut engine, 0.0, &[]).unwrap();
    engine.halt().unwrap();
    engine
}

fn loads(class: &str, values: &Edits) -> bool {
    oce_validate::validate(&graph(class, values)).is_ok()
}

fn set(engine: &mut Engine, class: &str, name: &str, value: &Value) -> Result<(), OcError> {
    engine.set_param(&format!("urn:test:{class}:block.{name}"), value.clone())
}

/// The table `engine` holds, pending edits included, in the order of `like`.
fn held(engine: &Engine, class: &str, like: &Edits) -> Edits {
    let value = |name: &str| engine.get_param(&format!("urn:test:{class}:block.{name}"));
    like.iter()
        .map(|(name, _)| (name.clone(), value(name).unwrap()))
        .collect()
}

fn same(left: &Edits, right: &Edits) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|((a, x), (b, y))| a == b && x.bit_eq(y))
}

fn times(values: &Edits) -> Vec<f64> {
    let time = |(name, value): &(String, Value)| match value {
        Value::Real(time) if name.starts_with("table_") && name.ends_with("_1") => Some(*time),
        _ => None,
    };
    values.iter().filter_map(time).collect()
}

fn falls(times: &[f64]) -> bool {
    times.windows(2).any(|pair| pair[1] < pair[0])
}

fn next_up(value: f64) -> f64 {
    f64::from_bits(value.to_bits() + 1)
}

/// Make `edits` in turn and the refused ones again, until none is left (`true`) or a round
/// changes nothing. Every refusal is the load's.
fn retry(engine: &mut Engine, class: &str, edits: &[(String, Value)]) -> bool {
    let mut left: Vec<_> = edits.iter().collect();
    while !left.is_empty() {
        let before = left.len();
        left.retain(|(name, value)| match set(engine, class, name, value) {
            Ok(()) => false,
            Err(OcError::ParamRange { .. }) => true,
            Err(error) => panic!("{class}.{name}: {error}"),
        });
        if left.len() == before {
            return false;
        }
    }
    true
}

/// Change every parameter of the table to its value in `target`, in one call.
fn set_all(engine: &mut Engine, class: &str, target: &[(String, Value)]) -> Result<(), OcError> {
    let path = |name: &str| format!("urn:test:{class}:block.{name}");
    let paths: Vec<_> = target.iter().map(|(name, _)| path(name)).collect();
    let values = target.iter().map(|(_, value)| value.clone());
    let changes: Vec<_> = paths.iter().map(String::as_str).zip(values).collect();
    let report = engine.set_params(&changes)?;
    assert!(report.findings.is_empty(), "{class}: {report:?}");
    Ok(())
}

/// `engine`, once resumed, gives what an engine loaded with `values` gives.
fn runs_like_a_load_of(mut engine: Engine, class: &str, values: &Edits) {
    let mut loaded = Engine::new();
    loaded
        .build_model_in_memory(graph(class, values), Some("urn:table"))
        .unwrap();
    assert!(engine.resume().unwrap().warnings.is_empty());
    for time in [0.0, 0.5, 1.0, 1.5, 2.0, 2.75, 3.0, 5.5] {
        advance(&mut engine, time, &[]).unwrap();
        advance(&mut loaded, time, &[]).unwrap();
        for ((path, value), (_, expected)) in
            output_image(&engine).iter().zip(output_image(&loaded))
        {
            assert!(
                value.bit_eq(&expected),
                "{class} {path} at {time}: {value:?}, {expected:?}"
            );
        }
    }
}

/// Each check a load makes on a table: refused at a change with the same error and the same text,
/// and with nothing changed.
#[test]
fn each_check_of_a_load_refuses_the_same_change_with_the_same_text() {
    let step = &[LOGICAL, INTEGERS][..];
    let outside = "must encode an Integer from -9007199254740992 to 9007199254740992; got";
    let cases: [(&[&str], &str, f64, &str); 18] = [
        (
            &CLASSES,
            "table_2_1",
            3.5,
            "nondecreasing time values; row 3 is before row 2",
        ),
        (
            &CLASSES,
            "table_3_1",
            0.5,
            "nondecreasing time values; row 3 is before row 2",
        ),
        (step, "table_3_1", 4.0, "must be smaller than `period`"),
        (step, "period", 3.0, "must be smaller than `period`"),
        (step, "timeScale", 2.0, "must be smaller than `period`"),
        (step, "table_1_1", 0.5, "must start at time 0"),
        (
            &[LOGICAL],
            "table_2_2",
            0.5,
            "must encode Boolean 0 or 1; got 0.5",
        ),
        (
            &[INTEGERS],
            "table_2_2",
            1.5,
            "must encode an Integer; got 1.5",
        ),
        (&[INTEGERS], "table_2_2", ABOVE_LIMIT, outside),
        (&[INTEGERS], "table_2_2", -ABOVE_LIMIT, outside),
        (
            &[INTEGERS],
            "table_2_2",
            9_223_372_036_854_775_808.0,
            outside,
        ),
        (&[INTEGERS], "table_2_2", 1e300, outside),
        (&CLASSES, "table_2_1", f64::NAN, "must be finite; got NaN"),
        (
            &CLASSES,
            "table_2_2",
            f64::INFINITY,
            "must be finite; got inf",
        ),
        (&CLASSES, "timeScale", 0.0, "`timeScale`"),
        (&CLASSES, "timeScale", -1.0, "`timeScale`"),
        (step, "period", 0.0, "`period`"),
        (step, "period", 1e-7, "`period`"),
    ];
    let mut tried = 0;
    for (classes, name, value, text) in cases {
        for &class in classes {
            let start = table(class, &[0.0, 1.0, 3.0], 1.0, 4.0);
            let mut edited = start.clone();
            let slot = edited.iter_mut().find(|(held, _)| held == name).unwrap();
            slot.1 = Value::Real(value);
            assert_refused_like_a_load(class, &start, &edited, name, text);
            tried += 1;
        }
    }
    assert_eq!(tried, 36);
    // A periodic Real table must span some time, whichever of the two values closes it.
    let flat = [
        ("extrapolation", 0.0, extrapolation(HOLD_LAST_POINT)),
        ("table_2_1", 1.0, extrapolation(PERIODIC)),
    ];
    for (name, last, kind) in flat {
        let mut start = table(REALS, &[0.0, last], 1.0, 0.0);
        start.last_mut().unwrap().1 = kind;
        let edited = table(REALS, &[0.0, 0.0], 1.0, 0.0);
        assert_refused_like_a_load(
            REALS,
            &start,
            &edited,
            name,
            "must span a positive time range",
        );
    }
}

/// `edited` is `start` with another value for `name`.
fn assert_refused_like_a_load(class: &str, start: &Edits, edited: &Edits, name: &str, text: &str) {
    let load = oce_validate::validate(&graph(class, edited)).expect_err(text);
    assert!(
        load.diagnostics
            .iter()
            .any(|finding| finding.message.contains(text)),
        "{class}.{name}: {load:?}"
    );
    let mut engine = stopped(class, start);
    let value = &edited.iter().find(|(held, _)| held == name).unwrap().1;
    let refused = set(&mut engine, class, name, value).expect_err(text);
    assert!(matches!(refused, OcError::ParamRange { .. }), "{refused:?}");
    assert_eq!(refused.diagnostics(), load.diagnostics, "{class}.{name}");
    // The table, the state and the pending edits are as they were.
    assert!(same(&held(&engine, class, start), start), "{class}.{name}");
    assert!(!engine.params_dirty, "{class}.{name}");
    let untouched = stopped(class, start);
    assert_eq!(
        engine.state_snapshot().unwrap().into_bytes(),
        untouched.state_snapshot().unwrap().into_bytes(),
        "{class}.{name}"
    );
}

/// The change is judged with the edits made before it, as `resume` will fold them in together.
#[test]
fn a_change_is_judged_together_with_the_pending_ones() {
    for class in [LOGICAL, INTEGERS] {
        let mut engine = stopped(class, &table(class, &[0.0, 2.0], 1.0, 4.0));
        let longer = table(class, &[0.0, 20.0], 1.0, 40.0);
        let (time, period) = (&longer[2], &longer[5]);
        assert!(set(&mut engine, class, &time.0, &time.1).is_err());
        set(&mut engine, class, &period.0, &period.1).unwrap();
        set(&mut engine, class, &time.0, &time.1).unwrap();
        // The model still holds a period of 4, which would allow a last time below it only.
        assert!(set(&mut engine, class, "period", &Value::Real(4.0)).is_err());
        // Nothing runs with a pending change: the engine takes no frame before `resume`.
        assert!(matches!(
            advance(&mut engine, 3.0, &[]),
            Err(OcError::State {
                source: crate::EngineStateError::PendingParameterEdits
            })
        ));
        runs_like_a_load_of(engine, class, &longer);
    }
}

/// A time is a time in a step table too: only the output cells must be whole (issue #1354).
#[test]
fn a_fractional_time_is_accepted_in_a_step_table_as_at_a_load() {
    for class in CLASSES {
        let mut engine = stopped(class, &table(class, &[0.0, 1.0, 3.0], 1.0, 4.0));
        set(&mut engine, class, "table_2_1", &Value::Real(1.5)).unwrap();
        runs_like_a_load_of(engine, class, &table(class, &[0.0, 1.5, 3.0], 1.0, 4.0));
    }
}

/// Up to 2^53 a model built in code gives each cell as written, loaded with it or changed to it.
#[test]
fn an_integer_cell_at_the_limit_runs_as_written() {
    let start = table(INTEGERS, &[0.0, 2.0], 1.0, 4.0);
    for (limit, whole) in [(LIMIT, 1_i64 << 53), (-LIMIT, -(1_i64 << 53))] {
        let mut target = start.clone();
        target[1].1 = Value::Real(limit);
        let mut engine = stopped(INTEGERS, &start);
        set(&mut engine, INTEGERS, "table_1_2", &Value::Real(limit)).unwrap();
        assert!(engine.resume().unwrap().warnings.is_empty());
        let mut loaded = stopped(INTEGERS, &target);
        assert!(loaded.resume().unwrap().warnings.is_empty());
        for engine in [&mut engine, &mut loaded] {
            for (time, expected) in [(0.0, whole), (1.0, whole), (2.0, 0), (5.0, whole)] {
                advance(engine, time, &[]).unwrap();
                let [(_, value)] = &output_image(engine)[..] else {
                    panic!("one output");
                };
                assert!(value.bit_eq(&Value::Integer(expected)), "{time}: {value:?}");
            }
        }
    }
}

struct XorShift(u64);

impl XorShift {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % bound as u64).expect("small")
    }

    fn pick(&mut self, items: &[f64]) -> f64 {
        items[self.below(items.len())]
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.below(last + 1));
        }
    }
}

/// Two tables of `rows` rows that load, whose times as written never fall. With `close`, times
/// one rounding step apart are among them.
fn random_table(class: &str, rng: &mut XorShift, rows: usize, close: bool) -> Edits {
    loop {
        let time_scale = rng.pick(&[0.05, 0.5, 0.55, 0.6, 0.7, 1.0, 3.0, 60.0, 3600.0]);
        let mut times = vec![0.0; rows];
        for time in &mut times[1..] {
            *time = rng.pick(&[0.0, 0.3, 0.7, 1.0, 1.1, 1.7, 1.9, 2.0, 5.0, 40.0]);
            if close && rng.below(2) == 0 {
                *time = next_up(*time);
            }
        }
        times.sort_by(f64::total_cmp);
        let last = times[rows - 1] * time_scale;
        let end = rng.pick(&[last * 1.01, last * 2.0, last + 1.0]);
        let mut values = table(class, &times, time_scale, end);
        if class == REALS && rng.below(3) == 0 {
            values.last_mut().unwrap().1 = extrapolation(HOLD_LAST_POINT);
        }
        if loads(class, &values) {
            return values;
        }
    }
}

/// Any table that loads is reached from any other in one call, whatever the order of the list.
#[test]
fn one_call_changes_a_table_into_any_other_that_loads() {
    let mut rng = XorShift(0x0CEB_1345_1354_0001);
    let mut on_the_way = 0;
    for class in CLASSES {
        for round in 0..200 {
            let close = round % 2 == 1;
            let rows = 2 + rng.below(4);
            let start = random_table(class, &mut rng, rows, close);
            let target = random_table(class, &mut rng, rows, close);
            let mut edits = target.clone();
            rng.shuffle(&mut edits);
            let mut engine = stopped(class, &start);
            let mut alone = edits.iter();
            on_the_way += usize::from(alone.any(|(name, value)| {
                let refused = set(&mut engine, class, name, value).is_err();
                set_all(&mut engine, class, &start).unwrap();
                refused
            }));
            set_all(&mut engine, class, &edits).unwrap();
            assert!(same(&held(&engine, class, &target), &target));
            runs_like_a_load_of(engine, class, &target);
        }
    }
    // Most of them have a change that the old values refuse.
    assert!(on_the_way > 300, "{on_the_way}");
}

/// A table that a load refuses is refused in one call too, with the findings of the load, and the
/// table before it stays.
#[test]
fn one_call_refuses_a_table_that_a_load_refuses() {
    for class in CLASSES {
        let start = table(class, &[0.0, 1.0, 3.0], 1.0, 4.0);
        let falling = table(class, &[0.0, 5.0, 2.0], 1.0, 9.0);
        let load = oce_validate::validate(&graph(class, &falling)).unwrap_err();
        let mut engine = stopped(class, &start);
        let refused = set_all(&mut engine, class, &falling).unwrap_err();
        assert!(
            matches!(refused, OcError::ParamsRefused { .. }),
            "{refused:?}"
        );
        assert_eq!(refused.diagnostics(), load.diagnostics, "{class}");
        assert!(same(&held(&engine, class, &start), &start), "{class}");
        runs_like_a_load_of(engine, class, &start);
    }
}

/// The parameters whose value differs, with the one in `target`.
fn changes(start: &Edits, target: &Edits) -> Edits {
    let differs = |((_, new), (_, old)): &(&(String, Value), &(String, Value))| !new.bit_eq(old);
    let pairs = target.iter().zip(start).filter(differs);
    pairs.map(|(edit, _)| edit.clone()).collect()
}

/// Every order of `edits`.
fn orders(edits: &[(String, Value)]) -> Vec<Edits> {
    if edits.is_empty() {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for first in 0..edits.len() {
        let mut rest = edits.to_vec();
        let edit = rest.remove(first);
        for mut order in orders(&rest) {
            order.insert(0, edit.clone());
            all.push(order);
        }
    }
    all
}

/// The table 0, 1.7 and a rounding step, 1.7 loads at a scale of 0.6 only. In a table with a
/// `period` no order of single changes leads from it to 0, 3.672, 3.672 at a scale of 0.5, and
/// none leads back, although both load. One call does both.
#[test]
fn one_call_leads_where_no_order_of_single_changes_does() {
    for class in CLASSES {
        let falling = table(class, &[0.0, next_up(1.7), 1.7], 0.6, 2.04);
        let other = table(class, &[0.0, 3.672, 3.672], 0.5, 2.04);
        assert!(falls(&times(&falling)) && !falls(&times(&other)));
        for (start, target) in [(&falling, &other), (&other, &falling)] {
            let changes = changes(start, target);
            assert_eq!(changes.len(), 3, "two times and `timeScale`");
            let mut reached = 0;
            for edits in orders(&changes) {
                reached += usize::from(retry(&mut stopped(class, start), class, &edits));
                let mut engine = stopped(class, start);
                set_all(&mut engine, class, &edits).unwrap();
                assert!(same(&held(&engine, class, target), target));
                runs_like_a_load_of(engine, class, target);
            }
            // A Real table has no `period` that holds the last time down.
            assert_eq!(reached, if class == REALS { 6 } else { 0 }, "{class}");
        }
    }
}

/// A scale so small that every time becomes 0 or the same tiny number: no limit of its own, at a
/// load or at a change.
#[test]
fn times_that_a_tiny_scale_makes_equal_are_judged_alike_at_a_load_and_at_a_change() {
    let tiny = f64::from_bits(1);
    for class in CLASSES {
        let falling = table(class, &[0.0, 0.4, 0.3], tiny, 4.0);
        let far_apart = table(class, &[0.0, 1.0, 3.0], tiny, 4.0);
        let start = table(class, &[0.0, 1.0, 3.0], 1.0, 4.0);
        // Three times the smallest number is a number of its own, so this keeps its order.
        assert!(loads(class, &far_apart));
        let mut engine = stopped(class, &start);
        set(&mut engine, class, "timeScale", &Value::Real(tiny)).unwrap();
        if class == REALS {
            // Every time is 0, so a periodic table spans no time.
            assert!(!loads(class, &falling));
            set_all(&mut engine, class, &falling).unwrap_err();
            continue;
        }
        // Every time is 0, so the order as written is not seen.
        assert!(loads(class, &falling));
        set_all(&mut engine, class, &falling).unwrap();
        // The scale cannot go back while the times fall.
        assert!(set(&mut engine, class, "timeScale", &Value::Real(1.0)).is_err());
        set_all(&mut engine, class, &start).unwrap();
        runs_like_a_load_of(engine, class, &start);
    }
    // A Real table that holds its last point needs no span.
    let mut held_last = table(REALS, &[0.0, 0.4, 0.3], tiny, 0.0);
    held_last.last_mut().unwrap().1 = extrapolation(HOLD_LAST_POINT);
    assert!(loads(REALS, &held_last));
    let mut engine = stopped(REALS, &table(REALS, &[0.0, 1.0, 3.0], 1.0, 0.0));
    set_all(&mut engine, REALS, &held_last).unwrap();
}
