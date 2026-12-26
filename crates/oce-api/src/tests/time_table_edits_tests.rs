//! A `TimeTable` edited on a stopped engine (issues #1345 and #1354): each change is judged as a
//! load judges the table it leaves, and any table a load accepts can be reached from any other.
//!
//! A load compares the times after it has multiplied them by `timeScale`. Two times that differ
//! by a rounding step can become one number there, so a table whose times, as written, fall by
//! that step loads. That is the one thing that can close every direct way between two tables;
//! the way through times of 0 is open always.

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

/// The way that is always open, from whatever table `engine` holds, exactly as documented on
/// `Engine::set_param`: no change on it is refused. For times that are not below 0.
fn through_zero(engine: &mut Engine, class: &str, target: &Edits) {
    let is_time = |name: &str| name.starts_with("table_") && name.ends_with("_1");
    let (new_times, rest): (Vec<_>, Vec<_>) = target.iter().partition(|(name, _)| is_time(name));
    let (last, rest): (Vec<_>, Vec<_>) = rest
        .into_iter()
        .partition(|(name, _)| name == "extrapolation");
    let mut steps: Edits = Vec::new();
    if !last.is_empty() {
        steps.push(("extrapolation".to_owned(), extrapolation(HOLD_LAST_POINT)));
    }
    steps.extend(
        new_times
            .iter()
            .map(|(name, _)| (name.clone(), Value::Real(0.0))),
    );
    steps.extend(rest.into_iter().cloned());
    steps.extend(new_times.into_iter().rev().cloned());
    steps.extend(last.into_iter().cloned());
    for (name, value) in &steps {
        set(engine, class, name, value).unwrap_or_else(|error| {
            panic!("{class}.{name} = {value:?}: {:?}", error.diagnostics())
        });
    }
    assert!(same(&held(engine, class, target), target), "{class}");
}

/// `engine`, once resumed, gives what an engine loaded with `values` gives.
fn runs_like_a_load_of(mut engine: Engine, class: &str, values: &Edits) {
    let mut loaded = Engine::new();
    loaded
        .build_model_in_memory(graph(class, values), Some("urn:table"))
        .unwrap();
    assert!(engine.resume().unwrap().findings.is_empty());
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
    let cases: [(&[&str], &str, f64, &str); 14] = [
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
    assert_eq!(tried, 32);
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
            Err(OcError::State(
                crate::EngineStateError::PendingParameterEdits
            ))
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

/// Between two tables whose times never fall, retrying the refused changes always ends. It can
/// stop short only on a mix of old and new times that falls by a rounding step, and the way
/// through 0 leads on from there as from everywhere.
#[test]
fn an_order_of_changes_exists_between_any_two_tables_whose_times_never_fall() {
    let mut rng = XorShift(0x0CEB_1345_1354_0001);
    let mut stopped_short = 0;
    for class in CLASSES {
        for round in 0..200 {
            let close = round % 2 == 1;
            let rows = 2 + rng.below(4);
            let start = random_table(class, &mut rng, rows, close);
            let target = random_table(class, &mut rng, rows, close);
            let mut engine = stopped(class, &start);
            let mut edits = target.clone();
            rng.shuffle(&mut edits);
            if retry(&mut engine, class, &edits) {
                assert!(same(&held(&engine, class, &target), &target));
            } else {
                let mix = times(&held(&engine, class, &target));
                assert!(
                    close && falls(&mix),
                    "{class}: {start:?} to {target:?} stops at {mix:?}"
                );
                stopped_short += 1;
            }
            assert!(engine.resume().unwrap().findings.is_empty());
            engine.halt().unwrap();
            through_zero(&mut engine, class, &target);
        }
    }
    assert!(stopped_short < 20, "{stopped_short}");
}

/// The table 0, 1.7 and a rounding step, 1.7 loads at a scale of 0.6 only, and from it every
/// first change to 0, 3.672, 3.672 at a scale of 0.5 is refused.
#[test]
fn a_table_whose_times_fall_by_a_rounding_step_may_need_the_way_through_zero() {
    for class in CLASSES {
        let start = table(class, &[0.0, next_up(1.7), 1.7], 0.6, 2.04);
        let target = table(class, &[0.0, 3.672, 3.672], 0.5, 2.04);
        assert!(falls(&times(&start)) && !falls(&times(&target)));
        let mut engine = stopped(class, &start);
        let refused: Vec<_> = target
            .iter()
            .filter(|(name, value)| set(&mut engine, class, name, value).is_err())
            .map(|(name, _)| name.as_str())
            .collect();
        if class == REALS {
            // No `period` holds the last time down, so the table can move row by row.
            assert_eq!(refused, ["table_2_1"]);
            assert!(retry(&mut engine, class, &target));
        } else {
            assert_eq!(refused, ["table_2_1", "table_3_1", "timeScale"]);
            assert!(same(&held(&engine, class, &start), &start));
        }
        let mut engine = stopped(class, &start);
        through_zero(&mut engine, class, &target);
        runs_like_a_load_of(engine, class, &target);
        // And back, to the table that falls.
        let mut engine = stopped(class, &target);
        through_zero(&mut engine, class, &start);
        runs_like_a_load_of(engine, class, &start);
    }
}

/// Neither table falls, and one order leads from the first to the second, but a wrong first change
/// leaves a mix that falls: from there only the way through 0 leads on.
#[test]
fn a_mix_of_old_and_new_times_can_fall_and_stop_the_retries() {
    for class in [LOGICAL, INTEGERS] {
        let start = table(class, &[0.0, 1.7, 1.7], 0.6, 2.04);
        let target = table(class, &[0.0, next_up(1.7), 3.672], 0.5, 2.04);
        let mut engine = stopped(class, &start);
        assert!(!retry(&mut engine, class, &target));
        assert!(falls(&times(&held(&engine, class, &target))));
        through_zero(&mut engine, class, &target);

        let mut engine = stopped(class, &start);
        let mut other_order = target.clone();
        other_order.reverse();
        assert!(retry(&mut engine, class, &other_order));
        runs_like_a_load_of(engine, class, &target);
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
            assert!(!retry(&mut engine, class, &falling));
            continue;
        }
        // Every time is 0, so the order as written is not seen.
        assert!(loads(class, &falling));
        assert!(retry(&mut engine, class, &falling));
        // The scale alone cannot go back while the times fall; the way through 0 can.
        assert!(set(&mut engine, class, "timeScale", &Value::Real(1.0)).is_err());
        through_zero(&mut engine, class, &start);
        runs_like_a_load_of(engine, class, &start);
    }
    // A Real table that holds its last point needs no span.
    let mut held_last = table(REALS, &[0.0, 0.4, 0.3], tiny, 0.0);
    held_last.last_mut().unwrap().1 = extrapolation(HOLD_LAST_POINT);
    assert!(loads(REALS, &held_last));
    let mut engine = stopped(REALS, &table(REALS, &[0.0, 1.0, 3.0], 1.0, 0.0));
    through_zero(&mut engine, REALS, &held_last);
}

/// A Real table may start before 0: those times go to 0 from the last of them up, and come back
/// from the first one down.
#[test]
fn a_real_table_with_times_below_zero_goes_through_zero_from_the_middle() {
    let start = table(REALS, &[-10.0, -5.0, 1.0, 2.0], 1.0, 0.0);
    let target = table(REALS, &[-8.0, -7.0, -6.0, 5.0], 2.0, 0.0);
    let mut engine = stopped(REALS, &start);
    let mut steps = vec![("extrapolation".to_owned(), extrapolation(HOLD_LAST_POINT))];
    let row = |row: usize| format!("table_{row}_1");
    steps.extend([2, 1, 3, 4].map(|index| (row(index), Value::Real(0.0))));
    steps.push(("timeScale".to_owned(), Value::Real(2.0)));
    let new = [(1, -8.0), (2, -7.0), (3, -6.0), (4, 5.0)];
    steps.extend(new.map(|(index, time)| (row(index), Value::Real(time))));
    steps.push(("extrapolation".to_owned(), extrapolation(PERIODIC)));
    for (name, value) in &steps {
        set(&mut engine, REALS, name, value).unwrap_or_else(|error| panic!("{name}: {error:?}"));
    }
    assert!(same(&held(&engine, REALS, &target), &target));
}
