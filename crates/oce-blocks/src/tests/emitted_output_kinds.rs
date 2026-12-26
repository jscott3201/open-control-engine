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
//! Each input follows its port's kind through the program `emitted_output_inputs` defines: a ramp,
//! an edge sweep in stride, product and split phases, then held values. A class that declares
//! settled event inputs runs once more with the `w` and `s` Booleans the graph appends after its
//! inputs, through all four combinations.
//!
//! # What is not
//!
//! Widths above 3, two probes at once beyond a rule's pair, probes on a shaped table, the
//! parameters in `emitted_output_tables`' pinned unvaried list, the edge pairs on two ports of one
//! kind that `emitted_output_inputs` says it does not meet, and input sequences other than this
//! one program are not covered: a block that emitted a wrong kind only on a path these leave
//! unvisited would be missed.

use std::collections::BTreeSet;

use super::common::*;
use super::emitted_output_inputs::{SPLIT_PORTS, STEPS, input_value};
use super::emitted_output_tables::{label, tables};
use super::mixed_feedthrough_grid::table;
use crate::{BlockSignature, PortNaming, RegistryEntry, registry};

/// Time increments between frames, cycled: a repeated timestamp (HostTick v1 advances state at an
/// equal time), then steps from a quarter second to an hour.
const TIME_STEPS: [f64; 12] = [
    0.0, 0.25, 0.5, 1.0, 1.0, 2.0, 5.0, 0.0, 15.0, 60.0, 600.0, 3600.0,
];

/// First frame times: zero, a day before it, and a UNIX-epoch time (calendar and sun sources read
/// model time as seconds from an epoch).
const ORIGINS: [f64; 3] = [0.0, -86_400.0, 1.7e9];

/// The kind a value carries on a port, or `None` for a variant no port carries.
fn emitted_kind(value: &Value) -> Option<PortKind> {
    match value {
        Value::Real(_) => Some(PortKind::Real),
        Value::Integer(_) => Some(PortKind::Integer),
        Value::Boolean(_) => Some(PortKind::Boolean),
        Value::String(_) | Value::Enum { .. } => None,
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
    // The time of the last frame the block took: the frame driver's step is measured from it.
    let mut previous = origin;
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
        let cx = Ctx::new(t, &diagnostics)
            .with_initial(initial)
            .with_step(if initial { 0.0 } else { t - previous });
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
                // The evaluator's order, and its two reasons to skip the advance.
                if !cx.is_initial() && cx.step() != 0.0 {
                    block.advance_state(&cx, &mut region);
                }
                block.emit_from_state(&cx, &values, &region, &mut emit);
                block.update_state(&cx, &values, &mut region);
                block.commit_state(&cx, &values, &mut region);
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
        previous = t;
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

/// `Stage` is built at two and three stages, with the hysteresis at the bounds of its
/// `0.001 <= h * n <= 0.5` rule, and the sweep steps it through every stage of each. The steps
/// come from the ramp the sweep opens with: with `holdDuration = 0`, once a `Stage` reaches its top
/// stage this program never brings it down again (issue #874), so later edges cannot do it.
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
