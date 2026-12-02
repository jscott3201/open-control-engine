//! The input program the emitted-output-kind test (`emitted_output_kinds`) drives every instance
//! with, and the pins on which values it puts side by side.
//!
//! Each input follows its port's kind. The edge sweep runs the [`PHASES`] in order over
//! [`REAL_EDGES`], [`INTEGER_EDGES`] and [`BOOLEAN_PATTERN`]; then runs of held values
//! ([`REAL_HOLDS`], [`INTEGER_HOLDS`], [`BOOLEAN_HOLDS`]) let timers, delays and samplers elapse.
//!
//! - The ramp phase walks the Real ports up [`REAL_RAMP`] before any edge, so a multi-stage
//!   `Stage` steps up through each stage. With `holdDuration = 0` a `Stage` at its top stage does
//!   not leave it again in this program (issue #874), so the ramp has to come first.
//! - The stride phases put port `p` at `s * p` edges past port 0 for each `s` of [`STRIDES`]: equal
//!   edges, each port one edge after the previous one and one before it (so `inf` meets `-inf`
//!   both ways round on consecutive ports), two, three and five apart.
//! - The product phase holds every port of a kind on one edge and walks every pair of a Real and an
//!   Integer edge, so an index of `i64::MIN` meets a NaN it selects.
//! - The split phases put the ports whose index has one bit set (then clear) one edge ahead of the
//!   rest, so any two of the first [`SPLIT_PORTS`] ports, consecutive or not, meet on adjacent
//!   edges both ways round: `inf` against `-inf`, `0` against `-0`, NaN against `-NaN`.
//!
//! Two ports `d` apart in index meet edges `s * d` apart in their list for each stride `s`, one
//! apart in either direction, and every Integer edge against every Real one. Other edge pairs on
//! two ports of one kind are not met.

use std::collections::BTreeSet;

use super::common::*;

/// One phase of the edge sweep: where each input port stands, in edges of its kind's list, at each
/// frame of the phase.
#[derive(Clone, Copy, Debug)]
pub(super) enum Phase {
    /// The Real ports on [`REAL_RAMP`]; the other ports on the frame's edge.
    Ramp,
    /// Port `p` is `stride * p` edges ahead of the frame's edge.
    Stride(isize),
    /// Every port of a kind on the same edge, through every pair of a Real and an Integer edge:
    /// the Real edge advances once per pass over the Integer edges, the Boolean pattern each frame.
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
}

/// The per-port offsets, in edges, of the stride phases.
pub(super) const STRIDES: [isize; 6] = [0, 1, -1, 2, 3, 5];

/// Bits of the port index the [`Phase::Split`] phases split on.
const SPLIT_BITS: usize = 4;
/// Input ports the split phases pair: every instance the sweep builds has at most this many.
pub(super) const SPLIT_PORTS: usize = 1 << SPLIT_BITS;

/// The phases of the edge sweep, in order: the ramp, each stride, the product, and each bit's
/// split and its flip.
const PHASES: [Phase; 2 + STRIDES.len() + 2 * SPLIT_BITS] = {
    let mut phases = [Phase::Product; 2 + STRIDES.len() + 2 * SPLIT_BITS];
    phases[0] = Phase::Ramp;
    let mut index = 0;
    while index < STRIDES.len() {
        phases[1 + index] = Phase::Stride(STRIDES[index]);
        index += 1;
    }
    let mut bit = 0;
    while bit < SPLIT_BITS {
        let at = 2 + STRIDES.len() + 2 * bit;
        phases[at] = Phase::Split {
            bit,
            flipped: false,
        };
        phases[at + 1] = Phase::Split { bit, flipped: true };
        bit += 1;
    }
    phases
};

/// Frames of a stride or split phase: one per entry of the longest edge list, so every port takes
/// every edge value of its kind in each phase.
const PHASE_STEPS: usize = REAL_EDGES.len();

/// Frames of `phase`.
const fn phase_steps(phase: Phase) -> usize {
    match phase {
        Phase::Ramp => REAL_RAMP.len() * RAMP_RUN,
        Phase::Product => REAL_EDGES.len() * INTEGER_EDGES.len(),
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
pub(super) const STEPS: usize = SWEEP_STEPS + HOLD_STEPS;

/// The Real ramp the sweep opens with: from zero through a quarter, a half and three quarters to
/// one, between the thresholds of a two- and a three-stage `Stage`, each value held for
/// [`RAMP_RUN`] frames.
const REAL_RAMP: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// Frames each ramp value lasts: two, so an edge-triggered `when` falls before the next step.
const RAMP_RUN: usize = 2;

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

// Every port takes every edge value of its kind within each phase.
const _: () = assert!(PHASE_STEPS >= INTEGER_EDGES.len() && PHASE_STEPS >= BOOLEAN_PATTERN.len());

/// The sweep phase frame `step` falls in and the frame's index within it, or `None` past the sweep.
fn phase_at(step: usize) -> Option<(Phase, usize)> {
    let mut local = step;
    for phase in PHASES {
        let steps = phase_steps(phase);
        if local < steps {
            return Some((phase, local));
        }
        local -= steps;
    }
    None
}

/// Input `port`'s value at frame `step`: the edge sweep, phase by phase, then held runs.
pub(super) fn input_value(kind: PortKind, port: usize, step: usize) -> Value {
    let Some((phase, local)) = phase_at(step) else {
        let index = (step - SWEEP_STEPS) / HOLD_RUN + port;
        return match kind {
            PortKind::Real => Value::Real(REAL_HOLDS[index % REAL_HOLDS.len()]),
            PortKind::Integer => Value::Integer(INTEGER_HOLDS[index % INTEGER_HOLDS.len()]),
            PortKind::Boolean => Value::Boolean(BOOLEAN_HOLDS[index % BOOLEAN_HOLDS.len()]),
        };
    };
    if let (Phase::Ramp, PortKind::Real) = (phase, kind) {
        return Value::Real(REAL_RAMP[local / RAMP_RUN]);
    }
    let edge = |len: usize| {
        let offset = match phase {
            Phase::Ramp => local,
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
    match kind {
        PortKind::Real => Value::Real(REAL_EDGES[edge(REAL_EDGES.len())]),
        PortKind::Integer => Value::Integer(INTEGER_EDGES[edge(INTEGER_EDGES.len())]),
        PortKind::Boolean => Value::Boolean(BOOLEAN_PATTERN[edge(BOOLEAN_PATTERN.len())]),
    }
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

/// The values `ports` (each with its kind) hold together at each frame of the edge sweep whose
/// phase `keep` accepts.
fn met(ports: &[(PortKind, usize)], keep: impl Fn(Phase) -> bool) -> BTreeSet<Vec<u64>> {
    (0..SWEEP_STEPS)
        .filter(|&step| phase_at(step).is_some_and(|(phase, _)| keep(phase)))
        .map(|step| {
            ports
                .iter()
                .map(|&(kind, port)| value_bits(&input_value(kind, port, step)))
                .collect()
        })
        .collect()
}

/// The pairs of values ports `first` (of kind `a`) and `second` (of kind `b`) hold together at
/// some frame of the edge sweep.
fn met_pairs(a: PortKind, first: usize, b: PortKind, second: usize) -> BTreeSet<(u64, u64)> {
    met(&[(a, first), (b, second)], |_| true)
        .into_iter()
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

#[test]
fn the_sweep_meets_strided_and_adjacent_edges_on_every_two_ports() {
    let reals: Vec<u64> = REAL_EDGES.iter().map(|x| x.to_bits()).collect();
    let integers: Vec<u64> = INTEGER_EDGES.iter().map(|n| n.cast_unsigned()).collect();
    let booleans: Vec<u64> = BOOLEAN_PATTERN.iter().map(|&b| u64::from(b)).collect();
    let kinds = [
        (PortKind::Real, &reals),
        (PortKind::Integer, &integers),
        (PortKind::Boolean, &booleans),
    ];
    for first in 0..SPLIT_PORTS {
        for second in (0..SPLIT_PORTS).filter(|&port| port != first) {
            let at = format!("ports {first} and {second}");
            let apart = second as isize - first as isize;
            for (kind, edges) in kinds {
                let pairs = met_pairs(kind, first, kind, second);
                let len = edges.len() as isize;
                let along =
                    |index: usize, by: isize| edges[(index as isize + by).rem_euclid(len) as usize];
                for (index, &edge) in edges.iter().enumerate() {
                    // Each stride `s` puts the second port `s * apart` edges along; the split
                    // phases put it one along either way, which meets `inf` against `-inf`, `0`
                    // against `-0` and NaN against `-NaN` both ways round.
                    let offsets = STRIDES.iter().map(|s| s * apart).chain([1, -1]);
                    for by in offsets {
                        let pair = (edge, along(index, by));
                        assert!(pairs.contains(&pair), "{kind:?} {at} {by} along: {pair:?}");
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
    let pairs = met_pairs(PortKind::Integer, 0, PortKind::Integer, 2);
    assert!(
        pairs.contains(&(1, 2)),
        "Integer 1 against 2 on ports 0 and 2"
    );
}

#[test]
fn four_boolean_ports_meet_every_combination() {
    let ports: Vec<(PortKind, usize)> = (0..4).map(|port| (PortKind::Boolean, port)).collect();
    assert_eq!(met(&ports, |_| true).len(), 16);
}

#[test]
fn no_stride_phase_repeats_a_pair_another_drove() {
    // The stride phases alone: the product and the higher-bit splits put ports 0 and 1 on equal
    // edges by design, as the zero stride does, so across all phases pairs repeat.
    let stride = |phase| matches!(phase, Phase::Stride(_));
    let pairs = met(&[(PortKind::Real, 0), (PortKind::Real, 1)], stride);
    assert_eq!(pairs.len(), STRIDES.len() * PHASE_STEPS);
}

#[test]
fn the_sweep_opens_on_the_real_ramp() {
    for step in 0..REAL_RAMP.len() * RAMP_RUN {
        let ramp = REAL_RAMP[step / RAMP_RUN];
        for port in 0..SPLIT_PORTS {
            let value = input_value(PortKind::Real, port, step);
            assert!(
                value.bit_eq(&Value::Real(ramp)),
                "step {step} port {port}: {value:?}"
            );
        }
    }
}
