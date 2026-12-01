//! Every registered class emits, on every output port and at every frame, a value of the kind its
//! resolved signature declares, and writes every declared output port at every frame (issue #532).
//!
//! `oce-graph`'s `eval_tick` stores whatever variant a block emits, and load validation checks a
//! connector's declared type against the signature's port kind, never what the block emits into
//! it. `FrameSlots::output_types()` (GitHub #525) reports each output's type from that connector,
//! and `oce-verify` refuses a type mismatch at bind time on that basis, so both rest on this
//! property. A port a block leaves unwritten keeps whatever its connector held before, which the
//! same reports would then describe as the frame's output.
//!
//! # What is driven
//!
//! The class list is the registry's own (`registry::all_entries()`), so a class registered later is
//! covered without editing this file, and the test fails when the registry and the public catalog
//! disagree. Each class is built:
//!
//! - from the empty parameter table (its defaults);
//! - at every point of the mixed-feedthrough grid (`mixed_feedthrough_grid`): every structural
//!   width over `0..=3`, every Boolean, every enumeration member, every structural selector vector
//!   and mask;
//! - at each of those again with each shape a matrix rule lets the table set ([`MATRIX_SHAPES`]
//!   for `RealMatrixElements`, [`TABLE_SHAPES`] for `TimeTableMatrix`, with the period and offsets
//!   the same rules name);
//! - at its defaults and at every grid point with each scalar probe of that grid (`probes`, one
//!   parameter at a time) the class's own single-parameter rules admit. A probe of a parameter that
//!   a rule over two parameters, an array or a table reads is skipped, never judged.
//!
//! Each instance runs [`STEPS`] frames from each of [`ORIGINS`], seeded by `init_state` and marked
//! initial on the first, as the frame driver runs it: `step_algebraic` for an `[A]` instance,
//! `emit_from_state` then `update_state` for an `[S]` one. Time advances by [`TIME_STEPS`], a
//! repeated timestamp included, and every frame must be one the block's time state represents.
//! Each input follows its port's kind: an edge sweep over every value of [`REAL_EDGES`],
//! [`INTEGER_EDGES`] or [`BOOLEAN_PATTERN`], then runs of held values ([`REAL_HOLDS`],
//! [`INTEGER_HOLDS`], [`BOOLEAN_HOLDS`]) so timers, delays and samplers elapse. A class that
//! declares settled event inputs runs once more with the `w` and `s` Booleans the graph appends
//! after its inputs, through all four combinations.
//!
//! # What is not
//!
//! String parameters, array members other than matrix and table cells and structural selectors
//! and masks, widths above 3, two probes at once and probes on a shaped table are not varied, and
//! the inputs are one fixed program rather than every sequence: a block that emitted a wrong kind
//! only on a path these leave unvisited would be missed.

use std::collections::BTreeSet;

use super::common::*;
use super::mixed_feedthrough_grid::{Point, axes, grid, probes, table};
use crate::{BlockSignature, ParamRule, PortNaming, RegistryEntry, TimeTableValues, registry};

/// Frames of the edge sweep, long enough for every port to take every edge value.
const SWEEP_STEPS: usize = 40;
/// Frames of held inputs after the sweep.
const HOLD_STEPS: usize = 24;
/// Frames each held input value lasts.
const HOLD_RUN: usize = 6;
/// Frames per run.
const STEPS: usize = SWEEP_STEPS + HOLD_STEPS;

/// Time increments between frames, cycled: a repeated timestamp (HostTick v1 advances state at an
/// equal time), then steps from a quarter second to an hour.
const TIME_STEPS: [f64; 12] = [
    0.0, 0.25, 0.5, 1.0, 1.0, 2.0, 5.0, 0.0, 15.0, 60.0, 600.0, 3600.0,
];

/// First frame times: zero, a day before it, and a UNIX-epoch time (calendar and sun sources read
/// model time as seconds from an epoch).
const ORIGINS: [f64; 3] = [0.0, -86_400.0, 1.7e9];

/// Real inputs of the sweep: zero of both signs, units, rounding ties, the 32- and 64-bit integer
/// limits a conversion saturates at, 2^53 (past it `f64` skips integers), the smallest subnormal
/// and normal, the largest finite of both signs, both infinities and NaN of both signs.
const REAL_EDGES: [f64; 28] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    -0.5,
    1.5,
    2.5,
    -2.5,
    100.0,
    -100.0,
    f64::MIN_POSITIVE,
    -f64::MIN_POSITIVE,
    f64::from_bits(1),
    9_007_199_254_740_992.0,
    -9_007_199_254_740_992.0,
    2_147_483_647.0,
    -2_147_483_648.0,
    9.223_372_036_854_776e18,
    -9.223_372_036_854_776e18,
    1.0e300,
    -1.0e300,
    f64::MAX,
    f64::MIN,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    -f64::NAN,
];

/// Integer inputs of the sweep: small values of both signs (selector indices in and out of range),
/// the 32-bit limits of CDL's Integer and one past them, and the 64-bit limits of the `i64` a
/// connector carries.
const INTEGER_EDGES: [i64; 16] = [
    0,
    1,
    -1,
    2,
    3,
    -2,
    4,
    7,
    100,
    -100,
    i32::MAX as i64,
    i32::MIN as i64,
    i32::MAX as i64 + 1,
    i64::MAX,
    i64::MIN,
    i64::MIN + 1,
];

/// Boolean inputs of the sweep: rises and falls one frame apart and held for two and three.
const BOOLEAN_PATTERN: [bool; 11] = [
    false, true, true, false, true, false, false, true, true, true, false,
];

/// Held Real values, each kept for [`HOLD_RUN`] frames.
const REAL_HOLDS: [f64; 5] = [0.0, 1.0, -1.0, 0.5, 2.0];

/// Held Integer values, each kept for [`HOLD_RUN`] frames.
const INTEGER_HOLDS: [i64; 5] = [0, 1, 2, 3, -1];

/// Held Boolean values, each kept for [`HOLD_RUN`] frames.
const BOOLEAN_HOLDS: [bool; 4] = [true, false, true, true];

// Every port takes every edge value of its kind within the sweep.
const _: () = assert!(
    SWEEP_STEPS >= REAL_EDGES.len()
        && SWEEP_STEPS >= INTEGER_EDGES.len()
        && SWEEP_STEPS >= BOOLEAN_PATTERN.len()
);

/// `(rows, columns)` of each matrix a `RealMatrixElements` rule lets a table set: a scalar gain, a
/// rectangle, a column and a row.
const MATRIX_SHAPES: [(usize, usize); 4] = [(1, 1), (2, 3), (3, 1), (1, 4)];

/// Each `TimeTable` matrix: its time stamps (a repeated stamp is a jump) and value-column count.
const TABLE_SHAPES: [(&[f64], usize); 3] = [
    (&[0.0, 5.0], 1),
    (&[0.0, 5.0, 10.0], 2),
    (&[0.0, 5.0, 5.0, 15.0], 3),
];

/// The period of a periodic step table, after its last stamp.
const TABLE_PERIOD: f64 = 30.0;

/// The kind a value carries on a port, or `None` for a variant no port carries.
fn emitted_kind(value: &Value) -> Option<PortKind> {
    match value {
        Value::Real(_) => Some(PortKind::Real),
        Value::Integer(_) => Some(PortKind::Integer),
        Value::Boolean(_) => Some(PortKind::Boolean),
        Value::String(_) | Value::Enum { .. } => None,
    }
}

/// Input `port`'s value at frame `step`: the edge sweep, then held runs. Ports start the sweep at
/// different offsets so two inputs of one kind differ.
fn input_value(kind: PortKind, port: usize, step: usize) -> Value {
    if step < SWEEP_STEPS {
        let index = step + 5 * port;
        return match kind {
            PortKind::Real => Value::Real(REAL_EDGES[index % REAL_EDGES.len()]),
            PortKind::Integer => Value::Integer(INTEGER_EDGES[index % INTEGER_EDGES.len()]),
            PortKind::Boolean => Value::Boolean(BOOLEAN_PATTERN[index % BOOLEAN_PATTERN.len()]),
        };
    }
    let index = (step - SWEEP_STEPS) / HOLD_RUN + port;
    match kind {
        PortKind::Real => Value::Real(REAL_HOLDS[index % REAL_HOLDS.len()]),
        PortKind::Integer => Value::Integer(INTEGER_HOLDS[index % INTEGER_HOLDS.len()]),
        PortKind::Boolean => Value::Boolean(BOOLEAN_HOLDS[index % BOOLEAN_HOLDS.len()]),
    }
}

/// What the runs found: frames run and refused, values emitted, and every breach of the property.
#[derive(Default)]
struct Tally {
    frames: usize,
    refused: usize,
    emissions: usize,
    kinds: BTreeSet<&'static str>,
    breaches: Vec<String>,
}

/// Run `block` for [`STEPS`] frames from `origin` and record each breach: an emitted variant other
/// than the port's declared kind, a port outside the resolved signature, or a declared port the
/// frame left unwritten. With `settled`, the `w` and `s` of each settled event input follow the
/// declared inputs. A frame whose time the block cannot represent is refused, as the frame driver
/// refuses it, and counted.
fn drive(
    block: &dyn Block,
    params: &ParamTable,
    origin: f64,
    settled: bool,
    label: &str,
    tally: &mut Tally,
) {
    let signature = block.resolved_signature();
    let inputs = signature.inputs.to_vec();
    let outputs = signature.outputs.to_vec();
    drop(signature);
    let hidden = if settled {
        block.settled_event_inputs().len()
    } else {
        0
    };
    let mut region = vec![0_u64; block.state_len()];
    block.init_state(&mut region, params);
    let diagnostics = NoopDiagnostics;
    let mut t = origin;
    let mut initial = true;
    for step in 0..STEPS {
        if step > 0 {
            t += TIME_STEPS[(step - 1) % TIME_STEPS.len()];
        }
        if !block.time_is_representable(t, &region) {
            tally.refused += 1;
            continue;
        }
        let mut values: Vec<Value> = inputs
            .iter()
            .enumerate()
            .map(|(port, kind)| input_value(*kind, port, step))
            .collect();
        for slot in 0..hidden {
            let combination = step + slot;
            values.push(Value::Boolean(combination & 1 == 1));
            values.push(Value::Boolean(combination & 2 == 2));
        }
        let cx = Ctx::new(t, &diagnostics).with_initial(initial);
        let mut written = vec![false; outputs.len()];
        let mut breaches = Vec::new();
        let mut emit = |port: usize, value: Value| {
            tally.emissions += 1;
            let Some(kind) = outputs.get(port) else {
                breaches.push(format!(
                    "emitted port {port} of {}: {value:?}",
                    outputs.len()
                ));
                return;
            };
            written[port] = true;
            match emitted_kind(&value) {
                Some(emitted) if emitted == *kind => {
                    tally.kinds.insert(match emitted {
                        PortKind::Real => "Real",
                        PortKind::Integer => "Integer",
                        PortKind::Boolean => "Boolean",
                    });
                }
                _ => breaches.push(format!("port {port} declares {kind:?}, emitted {value:?}")),
            }
        };
        match block.kind() {
            BlockKind::Algebraic => block.step_algebraic(&cx, &values, &mut emit),
            BlockKind::Stateful => {
                block.emit_from_state(&cx, &values, &region, &mut emit);
                block.update_state(&cx, &values, &mut region);
            }
        }
        for (port, kind) in outputs.iter().enumerate() {
            if !written[port] {
                breaches.push(format!("port {port} declares {kind:?} and was not written"));
            }
        }
        tally.breaches.extend(breaches.into_iter().map(|breach| {
            format!("{label} origin {origin} settled {settled} step {step} t {t}: {breach}")
        }));
        tally.frames += 1;
        initial = false;
    }
}

/// Whether every rule of a class admits `value` for parameter `name`. Single-parameter rules are
/// evaluated; a rule over two parameters, an array or a table that reads `name` refuses the probe
/// rather than judge it. Warning rules never refuse a load. Exhaustive, so a new rule kind does not
/// build until it is placed here.
fn admits(rules: &[ParamRule], name: &str, value: &Value) -> bool {
    let real = match value {
        Value::Real(x) => Some(*x),
        Value::Integer(n) => Some(*n as f64),
        _ => None,
    };
    let integer = match value {
        Value::Integer(n) => Some(*n),
        _ => None,
    };
    rules.iter().all(|rule| match *rule {
        ParamRule::Required { name: n, kind } => {
            n != name
                || match kind {
                    oce_model::ValueType::Real => real.is_some(),
                    oce_model::ValueType::Integer => integer.is_some(),
                    oce_model::ValueType::Boolean => matches!(value, Value::Boolean(_)),
                    oce_model::ValueType::String | oce_model::ValueType::Enum(_) => false,
                }
        }
        ParamRule::Boolean { name: n } => n != name || matches!(value, Value::Boolean(_)),
        ParamRule::Real { name: n } => n != name || real.is_some(),
        ParamRule::RealFinite { name: n } => n != name || real.is_some_and(f64::is_finite),
        ParamRule::RealGreaterThan { name: n, min } => n != name || real.is_some_and(|x| x > min),
        ParamRule::RealFiniteGreaterThan { name: n, min } => {
            n != name || real.is_some_and(|x| x.is_finite() && x > min)
        }
        ParamRule::RealGreaterOrEqual { name: n, min } => {
            n != name || real.is_some_and(|x| x >= min)
        }
        ParamRule::RealLessOrEqualConstant { name: n, max } => {
            n != name || real.is_some_and(|x| x <= max)
        }
        ParamRule::IntegerGreaterOrEqual { name: n, min } => {
            n != name || integer.is_some_and(|v| v >= min)
        }
        ParamRule::IntegerLessOrEqualConstant { name: n, max } => {
            n != name || integer.is_some_and(|v| v <= max)
        }
        ParamRule::Structural { name: n } | ParamRule::EnumMembers { name: n, .. } => n != name,
        ParamRule::RealLessOrEqual { lower, upper } => lower != name && upper != name,
        ParamRule::RealTimesIntegerInclusiveRange {
            real: r,
            integer: i,
            ..
        } => r != name && i != name,
        ParamRule::IntegerProductLessOrEqualConstant { left, right, .. } => {
            left != name && right != name
        }
        ParamRule::IntegerArrayElements { len, .. }
        | ParamRule::RealArrayElements { len, .. }
        | ParamRule::BooleanArrayElements { len, .. } => len != name,
        ParamRule::IntegerArrayElementsInRange { len, max, .. } => len != name && max != name,
        ParamRule::BooleanArrayTrueCountEquals { len, count, .. } => len != name && count != name,
        ParamRule::TimeTableMatrix {
            time_scale,
            period,
            extrapolation,
            ..
        } => time_scale != name && period != Some(name) && extrapolation != Some(name),
        // Array members and table cells: a probe sets a scalar, never one of these.
        ParamRule::StructuralArrayElements { .. }
        | ParamRule::RealMatrixElements { .. }
        | ParamRule::TimeTableOffset { .. } => true,
        ParamRule::RealLessOrEqualWarning { .. }
        | ParamRule::RealGreaterOrEqualScaledWarning { .. }
        | ParamRule::RealEqualWarning { .. } => true,
    })
}

/// A `TimeTable` value cell of the rule's kind: Reals of both signs, integer-valued Reals at the
/// 32-bit limit, or Booleans encoded `0`/`1`.
fn table_cell(values: TimeTableValues, row: usize, column: usize) -> f64 {
    let index = row + column;
    match values {
        TimeTableValues::Real => [-2.5, 0.0, 1.25, 1.0e6, -0.0][index % 5],
        TimeTableValues::Integer => [3.0, -1.0, 0.0, 2_147_483_647.0, -7.0][index % 5],
        TimeTableValues::Boolean => (index % 2) as f64,
    }
}

/// The parameters each matrix rule of `entry` lets a table set, one point per shape.
fn shapes(entry: &RegistryEntry) -> Vec<Point> {
    let rules = entry.param_rules();
    let mut shapes = Vec::new();
    for rule in rules {
        match *rule {
            ParamRule::RealMatrixElements { base, .. } => {
                for (rows, cols) in MATRIX_SHAPES {
                    let mut point = Point::new();
                    for row in 1..=rows {
                        for col in 1..=cols {
                            let sign = if (row + col) % 2 == 0 { 1.0 } else { -0.5 };
                            let gain = sign * ((row - 1) * cols + col - 1) as f64;
                            point.push((format!("{base}_{row}_{col}"), Value::Real(gain)));
                        }
                    }
                    shapes.push(point);
                }
            }
            ParamRule::TimeTableMatrix {
                base,
                values,
                period,
                ..
            } => {
                let offsets = rules.iter().find_map(|rule| match *rule {
                    ParamRule::TimeTableOffset {
                        base: offset,
                        table,
                    } if table == base => Some(offset),
                    _ => None,
                });
                for (stamps, columns) in TABLE_SHAPES {
                    let mut point = Point::new();
                    for (row, stamp) in stamps.iter().enumerate() {
                        point.push((format!("{base}_{}_1", row + 1), Value::Real(*stamp)));
                        for column in 1..=columns {
                            let cell = table_cell(values, row, column);
                            let name = format!("{base}_{}_{}", row + 1, column + 1);
                            point.push((name, Value::Real(cell)));
                        }
                    }
                    if let Some(period) = period {
                        point.push((period.to_owned(), Value::Real(TABLE_PERIOD)));
                    }
                    if let Some(offset) = offsets {
                        for column in 1..=columns {
                            let value = Value::Real(-1.5 * column as f64);
                            point.push((format!("{offset}_{column}"), value));
                        }
                    }
                    shapes.push(point);
                }
            }
            _ => {}
        }
    }
    shapes
}

/// Every parameter table `entry` is built at: its defaults, every grid point, each shape on each of
/// those, and each admitted probe on each of those but the shapes.
fn tables(entry: &RegistryEntry) -> Vec<Point> {
    let mut points: Vec<Point> = vec![Vec::new()];
    points.extend(grid(&axes(entry)).into_iter().filter(|p| !p.is_empty()));
    let shapes = shapes(entry);
    let mut tables = Vec::with_capacity(points.len() * (1 + shapes.len()));
    for point in &points {
        tables.push(point.clone());
        for shape in &shapes {
            let mut shaped = point.clone();
            shaped.extend(shape.iter().cloned());
            tables.push(shaped);
        }
    }
    let rules = entry.param_rules();
    for (name, values) in probes(entry) {
        for value in values.iter().filter(|value| admits(rules, name, value)) {
            for point in &points {
                let mut probed = point.clone();
                probed.push((name.to_owned(), value.clone()));
                tables.push(probed);
            }
        }
    }
    tables
}

/// `class [name=value ...]`, or `class [defaults]`, for a breach message.
fn label(class_path: &str, point: &[(String, Value)]) -> String {
    if point.is_empty() {
        return format!("{class_path} [defaults]");
    }
    let params: Vec<String> = point
        .iter()
        .map(|(name, value)| format!("{name}={value:?}"))
        .collect();
    format!("{class_path} [{}]", params.join(" "))
}

#[test]
#[allow(clippy::print_stdout)] // The totals are the measured evidence the PR pastes.
fn every_registered_class_emits_its_declared_kind_on_every_output_at_every_frame() {
    let entries: Vec<&RegistryEntry> = registry::all_entries().collect();
    let catalog = crate::catalog();
    assert_eq!(
        entries.len(),
        catalog.len(),
        "the registry and the catalog disagree in count"
    );
    let registered: Vec<&str> = entries.iter().map(|entry| entry.class_path).collect();
    let published: Vec<&str> = catalog.iter().map(|entry| entry.class_path).collect();
    assert_eq!(registered, published, "the registry and the catalog differ");

    let mut tally = Tally::default();
    let (mut built, mut settled_tables) = (0, 0);
    let mut instance_kinds = BTreeSet::new();
    for (entry, published) in entries.iter().zip(catalog) {
        // The catalog publishes the default instance's output kinds; the property is about them.
        let defaults = (entry.make)(&ParamTable::default());
        let default_outputs = defaults.resolved_signature().outputs.to_vec();
        let catalog_outputs: Vec<PortKind> = published.outputs.iter().map(|p| p.kind).collect();
        assert_eq!(default_outputs, catalog_outputs, "{}", entry.class_path);
        let mut arities = BTreeSet::new();
        for point in tables(entry) {
            let params = table(&point);
            let block = (entry.make)(&params);
            let signature = block.resolved_signature();
            arities.insert((signature.inputs.len(), signature.outputs.len()));
            drop(signature);
            instance_kinds.insert(block.kind() == BlockKind::Stateful);
            let label = label(entry.class_path, &point);
            let settled: &[bool] = if block.settled_event_inputs().is_empty() {
                &[false]
            } else {
                settled_tables += 1;
                &[false, true]
            };
            for origin in ORIGINS {
                for &settled in settled {
                    drive(block.as_ref(), &params, origin, settled, &label, &mut tally);
                }
            }
            built += 1;
        }
        // A width- or shape-driven class must be driven at a width other than its default's.
        if published.naming != PortNaming::Named {
            assert!(
                arities.len() >= 2,
                "{}: no table moved its arity from the default {arities:?}",
                entry.class_path
            );
        }
    }
    println!(
        "classes={} tables={built} settled_tables={settled_tables} frames={} emissions={}",
        entries.len(),
        tally.frames,
        tally.emissions
    );
    // Not vacuous: every frame ran, both execution classes and all three kinds were exercised.
    assert_eq!(tally.refused, 0, "frames refused for their time");
    assert_eq!(
        instance_kinds.len(),
        2,
        "both [A] and [S] instances were driven"
    );
    assert_eq!(tally.kinds.len(), 3, "emitted kinds {:?}", tally.kinds);
    assert!(
        settled_tables > 0,
        "no class declares a settled event input"
    );
    assert!(
        tally.breaches.is_empty(),
        "{} breaches; the first:\n{}",
        tally.breaches.len(),
        tally.breaches[..tally.breaches.len().min(20)].join("\n")
    );
}

/// A block that breaks the property three ways at every frame: a Real on its Integer port, its
/// Boolean port never written, and an emission on a port past its signature.
struct Miswired;

impl Block for Miswired {
    fn signature(&self) -> &'static BlockSignature {
        static SIGNATURE: BlockSignature = BlockSignature {
            class_path: "Test.Miswired",
            inputs: &[PortKind::Real],
            outputs: &[PortKind::Real, PortKind::Integer, PortKind::Boolean],
            stateful: false,
        };
        &SIGNATURE
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        true
    }

    fn step_algebraic(&self, _ctx: &Ctx<'_>, inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        emit(0, inputs[0].clone());
        emit(1, Value::Real(1.0));
        emit(3, Value::Boolean(true));
    }
}

/// A stateful block that emits its declared Real until its last frame, then an Integer.
struct LateMiskind;

impl Block for LateMiskind {
    fn signature(&self) -> &'static BlockSignature {
        static SIGNATURE: BlockSignature = BlockSignature {
            class_path: "Test.LateMiskind",
            inputs: &[],
            outputs: &[PortKind::Real],
            stateful: true,
        };
        &SIGNATURE
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Stateful
    }

    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false
    }

    fn state_len(&self) -> usize {
        1
    }

    fn emit_from_state(
        &self,
        _ctx: &Ctx<'_>,
        _inputs: &[Value],
        region: &[u64],
        emit: &mut dyn FnMut(usize, Value),
    ) {
        if region[0] + 1 == STEPS as u64 {
            emit(0, Value::Integer(0));
        } else {
            emit(0, Value::Real(0.0));
        }
    }

    fn update_state(&self, _ctx: &Ctx<'_>, _inputs: &[Value], region: &mut [u64]) {
        region[0] += 1;
    }
}

#[test]
fn the_check_reports_a_wrong_kind_an_unwritten_port_and_a_port_past_the_signature() {
    let tally = control_run(&Miswired, "Test.Miswired");
    assert_eq!(tally.frames, STEPS);
    let breaches = &tally.breaches;
    assert_eq!(breaches.len(), 3 * STEPS, "{breaches:?}");
    // In emission order, then the unwritten port.
    let expected = [
        "port 1 declares Integer, emitted Real(1.0)",
        "emitted port 3 of 3: Boolean(true)",
        "port 2 declares Boolean and was not written",
    ]
    .map(|breach| format!("Test.Miswired origin 0 settled false step 0 t 0: {breach}"));
    assert_eq!(breaches[..3], expected, "{breaches:?}");
    let last = format!("step {} ", STEPS - 1);
    assert!(breaches[3 * STEPS - 1].contains(&last), "{breaches:?}");
}

#[test]
fn the_check_reads_every_frame_to_the_last() {
    let tally = control_run(&LateMiskind, "Test.LateMiskind");
    assert_eq!(tally.frames, STEPS);
    let breaches = &tally.breaches;
    assert_eq!(breaches.len(), 1, "{breaches:?}");
    let last = format!("step {} ", STEPS - 1);
    assert!(breaches[0].contains(&last), "{breaches:?}");
    assert!(
        breaches[0].ends_with("port 0 declares Real, emitted Integer(0)"),
        "{breaches:?}"
    );
}

/// One run of a synthetic control block from time zero, without settled inputs.
fn control_run(block: &dyn Block, label: &str) -> Tally {
    let mut tally = Tally::default();
    drive(block, &ParamTable::default(), 0.0, false, label, &mut tally);
    tally
}
