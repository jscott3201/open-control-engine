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
//! covered without editing this file. Every listed path must be listed once and resolve through
//! `registry::lookup` to its own entry, the constructor a load uses. The public catalog is built
//! from the same list; that it still lists every class in order, with the default instance's output
//! kinds, guards a future filter of the catalog, not the registry. Each class is built at every
//! parameter table `emitted_output_tables` derives for it: its defaults, every grid point, matrix
//! and table shapes, array members and admitted single and pair probes.
//!
//! Each instance runs [`STEPS`] frames from each of [`ORIGINS`], seeded by `init_state` and marked
//! initial on the first, as the frame driver runs it: `step_algebraic` for an `[A]` instance,
//! `emit_from_state` then `update_state` for an `[S]` one. Time advances by [`TIME_STEPS`], a
//! repeated timestamp included, and every frame must be one the block's time state represents.
//! Each input follows its port's kind: an edge sweep over every value of [`REAL_EDGES`],
//! [`INTEGER_EDGES`] or [`BOOLEAN_PATTERN`] in the [`PHASES`], then runs of held values
//! ([`REAL_HOLDS`], [`INTEGER_HOLDS`], [`BOOLEAN_HOLDS`]) so timers, delays and samplers elapse.
//! The product phase holds every port of a kind on the same edge, so `0 / 0`, `inf / inf` and NaN
//! against NaN meet, and walks every pair of a Real and an Integer edge, so an index of `i64::MIN`
//! meets a NaN it selects. The split phases put the ports whose index has one bit set (or clear)
//! one edge ahead of the rest, so any two of the first [`SPLIT_PORTS`] ports, consecutive or not,
//! meet on adjacent edges both ways round: `inf` against `-inf`, `0` against `-0`, NaN against
//! `-NaN`. The stride phase puts the ports five edges apart. A class that declares settled event
//! inputs runs once more with the `w` and `s` Booleans the graph appends after its inputs, through
//! all four combinations.
//!
//! # What is not
//!
//! Widths above 3, two probes at once beyond a rule's pair, probes on a shaped table, the
//! parameters in `emitted_output_tables`' pinned unvaried list, two ports of one kind on edges
//! neither equal, adjacent nor a stride apart in their list, and input sequences other than this one program are not covered: a block that emitted a wrong kind only on a path these leave
//! unvisited would be missed.

use std::collections::BTreeSet;

use super::common::*;
use super::emitted_output_tables::{label, tables};
use super::mixed_feedthrough_grid::table;
use crate::{BlockSignature, PortNaming, RegistryEntry, registry};

/// One phase of the edge sweep: where each input port stands, in edges of its kind's list, at each
/// frame of the phase.
#[derive(Clone, Copy, Debug)]
enum Phase {
    /// Every port of a kind on the same edge, through every pair of a Real and an Integer edge:
    /// the Real edge advances once per pass over the Integer edges, the Boolean pattern every frame.
    Product,
    /// Every port on the frame's edge but those whose index has bit `bit` set (clear, when
    /// `flipped`), which are one edge ahead: across the bits and both flips, each ordered pair of
    /// ports below [`SPLIT_PORTS`] meets on adjacent edges both ways round.
    Split {
        /// The bit of the port index that puts a port ahead.
        bit: usize,
        /// Whether the ports with the bit clear are the ones ahead.
        flipped: bool,
    },
    /// Port `p` is `stride * p` edges ahead of the frame's edge.
    Stride(isize),
}

/// Bits of the port index the [`Phase::Split`] phases split on.
const SPLIT_BITS: usize = 4;
/// Input ports the split phases pair: every instance the sweep builds has at most this many.
const SPLIT_PORTS: usize = 1 << SPLIT_BITS;

/// The phases of the edge sweep, in order: the product, each bit's split and its flip, and ports
/// five edges apart.
const PHASES: [Phase; 2 * SPLIT_BITS + 2] = {
    let mut phases = [Phase::Product; 2 * SPLIT_BITS + 2];
    let mut bit = 0;
    while bit < SPLIT_BITS {
        phases[2 * bit + 1] = Phase::Split {
            bit,
            flipped: false,
        };
        phases[2 * bit + 2] = Phase::Split { bit, flipped: true };
        bit += 1;
    }
    phases[2 * SPLIT_BITS + 1] = Phase::Stride(5);
    phases
};

/// Frames of a split or stride phase: one per entry of the longest edge list, so every port takes
/// every edge value of its kind in each phase.
const PHASE_STEPS: usize = REAL_EDGES.len();
/// Frames of the product phase: one per pair of a Real and an Integer edge.
const PRODUCT_STEPS: usize = REAL_EDGES.len() * INTEGER_EDGES.len();

/// Frames of `phase`.
const fn phase_steps(phase: Phase) -> usize {
    match phase {
        Phase::Product => PRODUCT_STEPS,
        Phase::Split { .. } | Phase::Stride(_) => PHASE_STEPS,
    }
}

/// Frames of the edge sweep.
const SWEEP_STEPS: usize = {
    let (mut index, mut steps) = (0, 0);
    while index < PHASES.len() {
        steps += phase_steps(PHASES[index]);
        index += 1;
    }
    steps
};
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

/// Real inputs of the sweep: zero of both signs, a quarter, units, rounding ties, the 32- and
/// 64-bit integer limits a conversion saturates at, 2^53 (past it `f64` skips integers), the
/// smallest subnormal and normal, the largest finite of both signs, both infinities and NaN of both
/// signs. The list opens with a ramp from zero through a quarter and a half to one, which the
/// product phase holds each value of for a pass over the Integer edges, so a multi-stage `Stage`
/// steps up through each stage before any later edge sends it to its top.
const REAL_EDGES: [f64; 29] = [
    0.0,
    -0.0,
    0.25,
    0.5,
    1.0,
    -1.0,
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

// Every port takes every edge value of its kind within each phase.
const _: () = assert!(PHASE_STEPS >= INTEGER_EDGES.len() && PHASE_STEPS >= BOOLEAN_PATTERN.len());

/// The kind a value carries on a port, or `None` for a variant no port carries.
fn emitted_kind(value: &Value) -> Option<PortKind> {
    match value {
        Value::Real(_) => Some(PortKind::Real),
        Value::Integer(_) => Some(PortKind::Integer),
        Value::Boolean(_) => Some(PortKind::Boolean),
        Value::String(_) | Value::Enum { .. } => None,
    }
}

/// Input `port`'s value at frame `step`: the edge sweep, phase by phase, then held runs.
fn input_value(kind: PortKind, port: usize, step: usize) -> Value {
    let mut local = step;
    for phase in PHASES {
        let steps = phase_steps(phase);
        if local >= steps {
            local -= steps;
            continue;
        }
        let edge = |len: usize| {
            let offset = match phase {
                Phase::Product => match kind {
                    PortKind::Real => local / INTEGER_EDGES.len(),
                    PortKind::Integer | PortKind::Boolean => local,
                },
                Phase::Split { bit, flipped } => {
                    local + usize::from(((port >> bit) & 1 == 1) != flipped)
                }
                Phase::Stride(stride) => {
                    (local as isize + stride * port as isize).rem_euclid(len as isize) as usize
                }
            };
            offset % len
        };
        return match kind {
            PortKind::Real => Value::Real(REAL_EDGES[edge(REAL_EDGES.len())]),
            PortKind::Integer => Value::Integer(INTEGER_EDGES[edge(INTEGER_EDGES.len())]),
            PortKind::Boolean => Value::Boolean(BOOLEAN_PATTERN[edge(BOOLEAN_PATTERN.len())]),
        };
    }
    let index = local / HOLD_RUN + port;
    match kind {
        PortKind::Real => Value::Real(REAL_HOLDS[index % REAL_HOLDS.len()]),
        PortKind::Integer => Value::Integer(INTEGER_HOLDS[index % INTEGER_HOLDS.len()]),
        PortKind::Boolean => Value::Boolean(BOOLEAN_HOLDS[index % BOOLEAN_HOLDS.len()]),
    }
}

/// What the runs found: frames run and refused, values emitted, and every breach of the property;
/// with `integers` set, every Integer value emitted too.
#[derive(Default)]
struct Tally {
    frames: usize,
    refused: usize,
    emissions: usize,
    kinds: BTreeSet<&'static str>,
    breaches: Vec<String>,
    integers: Option<BTreeSet<i64>>,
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
            if let (Some(integers), Value::Integer(n)) = (tally.integers.as_mut(), &value) {
                integers.insert(*n);
            }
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

#[test]
#[allow(clippy::print_stdout)] // The totals are the measured evidence the PR pastes.
fn every_registered_class_emits_its_declared_kind_on_every_output_at_every_frame() {
    let entries: Vec<&RegistryEntry> = registry::all_entries().collect();
    let mut paths = BTreeSet::new();
    for entry in &entries {
        assert!(
            paths.insert(entry.class_path),
            "{} is registered twice",
            entry.class_path
        );
        let found = registry::lookup(entry.class_path).expect("a registered path resolves");
        assert!(
            core::ptr::eq(found, *entry),
            "{}: lookup resolves another entry",
            entry.class_path
        );
    }
    // The catalog is built from the same list: this guards a filter of it, not the registry.
    let catalog = crate::catalog();
    let registered: Vec<&str> = entries.iter().map(|entry| entry.class_path).collect();
    let published: Vec<&str> = catalog.iter().map(|entry| entry.class_path).collect();
    assert_eq!(
        registered, published,
        "the catalog no longer lists the registry"
    );

    let mut tally = Tally::default();
    let (mut built, mut settled_tables, mut widest) = (0, 0, 0);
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
            widest = widest.max(signature.inputs.len());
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
        "classes={} tables={built} settled_tables={settled_tables} widest={widest} frames={} \
         emissions={}",
        entries.len(),
        tally.frames,
        tally.emissions
    );
    // Not vacuous: every frame ran, both execution classes and all three kinds were exercised.
    assert_eq!(tally.refused, 0, "frames refused for their time");
    // The split phases pair every two ports only below `SPLIT_PORTS`.
    assert!(
        widest <= SPLIT_PORTS,
        "an instance has {widest} inputs; raise SPLIT_BITS"
    );
    assert_eq!(instance_kinds.len(), 2, "both [A] and [S] instances");
    assert_eq!(tally.kinds.len(), 3, "emitted kinds {:?}", tally.kinds);
    assert!(settled_tables > 0, "no settled event input");
    assert!(
        tally.breaches.is_empty(),
        "{} breaches; the first:\n{}",
        tally.breaches.len(),
        tally.breaches[..tally.breaches.len().min(20)].join("\n")
    );
}

/// A swept value as comparable bits: a Real's bit pattern, an Integer's, a Boolean as 0 or 1.
fn value_bits(value: &Value) -> u64 {
    match value {
        Value::Real(x) => x.to_bits(),
        Value::Integer(n) => n.cast_unsigned(),
        Value::Boolean(b) => u64::from(*b),
        other => panic!("{other:?} is never swept"),
    }
}

/// The pairs of values ports `first` (of kind `a`) and `second` (of kind `b`) hold together at
/// some frame of the edge sweep.
fn met_pairs(a: PortKind, first: usize, b: PortKind, second: usize) -> BTreeSet<(u64, u64)> {
    (0..SWEEP_STEPS)
        .map(|step| {
            let left = value_bits(&input_value(a, first, step));
            (left, value_bits(&input_value(b, second, step)))
        })
        .collect()
}

#[test]
fn the_sweep_meets_equal_and_adjacent_edges_on_every_two_ports() {
    let reals: Vec<u64> = REAL_EDGES.iter().map(|x| x.to_bits()).collect();
    let integers: Vec<u64> = INTEGER_EDGES.iter().map(|n| n.cast_unsigned()).collect();
    for first in 0..SPLIT_PORTS {
        for second in (0..SPLIT_PORTS).filter(|&port| port != first) {
            let at = format!("ports {first} and {second}");
            // Each edge against itself and against its neighbours on either side, which puts
            // `inf` against `-inf`, `0` against `-0` and NaN against `-NaN` both ways round.
            for (kind, edges) in [(PortKind::Real, &reals), (PortKind::Integer, &integers)] {
                let pairs = met_pairs(kind, first, kind, second);
                for (index, &edge) in edges.iter().enumerate() {
                    let next = edges[(index + 1) % edges.len()];
                    for pair in [(edge, edge), (edge, next), (next, edge)] {
                        assert!(pairs.contains(&pair), "{kind:?} {at}: {pair:?}");
                    }
                }
            }
            // Every Integer edge against every Real edge, as an index meets the value it selects.
            let pairs = met_pairs(PortKind::Integer, first, PortKind::Real, second);
            for &integer in &integers {
                for &real in &reals {
                    assert!(pairs.contains(&(integer, real)), "{at}: {integer} {real}");
                }
            }
        }
    }
    // The pairs a delta review named, spelled out.
    let infinity = f64::INFINITY;
    let named = [(0.0, -0.0), (infinity, -infinity), (f64::NAN, -f64::NAN)];
    for (first, second) in [(0, 2), (1, 3), (0, 4)] {
        let pairs = met_pairs(PortKind::Real, first, PortKind::Real, second);
        for (a, b) in named {
            assert!(pairs.contains(&(a.to_bits(), b.to_bits())), "{a} {b}");
            assert!(pairs.contains(&(b.to_bits(), a.to_bits())), "{b} {a}");
        }
    }
    let pairs = met_pairs(PortKind::Integer, 0, PortKind::Real, 1);
    assert!(pairs.contains(&(i64::MIN.cast_unsigned(), f64::NAN.to_bits())));
}

/// `Stage` is built at two and three stages, with the hysteresis at the bounds of its
/// `0.001 <= h * n <= 0.5` rule, and the sweep steps it through every stage of each.
#[test]
fn stage_is_driven_through_every_stage_at_two_and_three_stages() {
    let entry = registry::lookup("CDL.Integers.Stage").expect("registered");
    let mut reached: std::collections::BTreeMap<i64, BTreeSet<i64>> = Default::default();
    let mut built = BTreeSet::new();
    for point in tables(entry) {
        let n = match point.iter().find(|(name, _)| name == "n") {
            Some((_, Value::Integer(n))) => *n,
            Some((_, other)) => panic!("n = {other:?}"),
            None => continue,
        };
        if let Some((_, Value::Real(h))) = point.iter().find(|(name, _)| name == "h") {
            built.insert((n, h.to_bits()));
        }
        let params = table(&point);
        let block = (entry.make)(&params);
        let mut tally = Tally {
            integers: Some(BTreeSet::new()),
            ..Tally::default()
        };
        drive(block.as_ref(), &params, 0.0, false, "Stage", &mut tally);
        assert!(tally.breaches.is_empty(), "{:?}", tally.breaches);
        reached
            .entry(n)
            .or_default()
            .extend(tally.integers.expect("recorded"));
    }
    for n in [2, 3] {
        for bound in [0.001, 0.5] {
            let h = bound / n as f64;
            assert!(
                built.contains(&(n, h.to_bits())),
                "never built at n = {n}, h = {h}"
            );
        }
    }
    for n in [1, 2, 3] {
        let stages: BTreeSet<i64> = (0..=n).collect();
        let at = reached
            .get(&n)
            .unwrap_or_else(|| panic!("never built at n = {n}"));
        assert!(at.is_superset(&stages), "n = {n} reached {at:?}");
    }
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
