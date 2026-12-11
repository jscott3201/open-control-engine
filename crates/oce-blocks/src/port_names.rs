//! Declared CDL port names for every block class whose interface is fixed-arity.
//!
//! # Why the registry needs names at all
//!
//! A CXF document lists a block's ports as an array, and the resolver takes position from array
//! order. Nothing downstream checks a port's identity: the arity guard compares counts, and
//! `oce-validate`'s `check_ports_dir` compares each position's kind. A transposition between two
//! ports of the **same kind** passes both and silently computes a different answer — `CDL.Reals.PID`
//! with `u_s`/`u_m` swapped inverts the control action.
//!
//! That is not a hypothetical. The reference CDL toolchain, `modelica-json`, renders a class's
//! connectors sorted **alphabetically by label** rather than in declaration order: its own
//! `CDL.Reals.PID` lists `u_m` before `u_s`, where the Modelica source declares `u_s` first.
//!
//! That sort is **case-insensitive** — measured, not assumed: of the 50 multi-input classes in the
//! reference output, 50 are consistent with a case-insensitive ordering and only 46 with a
//! case-sensitive one, and the four that distinguish them settle it. Twelve class sides reorder
//! under it without changing their kind sequence, so the kind check cannot see any of them. Eleven
//! are input sides — `Reals.PID`, `Reals.Line`, `Logical.Latch`, `Logical.Toggle`, `Logical.Proof`,
//! `Logical.TimerAccumulating`, `Logical.TrueHoldWithReset`, `Integers.OnCounter`, and the three
//! `Psychrometrics.*_TDryBulPhi` classes — and one is an output side, `Integers.Change`, whose
//! `y, up, down` are all `Boolean`. Every one of the twelve carries names here.
//!
//! Names give the resolver something to bind against, so a document that orders its ports
//! differently can be **wired correctly** rather than rejected. Ordering is a renderer's choice;
//! identity is not.
//!
//! # What is deliberately absent
//!
//! [`port_names`] returns `None` for 28 of the 136 registered classes. Their names depend on
//! the configured shape; [`crate::resolved_ports()`] supplies them in signature order:
//!
//! - **25 width-driven classes.** Upstream declares one array connector (`u[nin]`) where this
//!   engine carries N flattened scalars, so there is no 1:1 name correspondence to record.
//! - **The three `Sources.TimeTable` classes.** Upstream declares an array output `y[nout]` while
//!   the configured class has one element per value column, including `y_1` for a singleton.
//!
//! `CDL.Logical.TrueHoldWithReset` is named, and it is the one entry with no upstream source to
//! check against — the class is absent from current Buildings master, so no vendored `.mo` exists
//! and `fixture_port_order` skips it.
//!
//! **This entry records our own interface, and upstream's differs — verified, not assumed.** The
//! OBC CDL Logical catalog declares `TrueHoldWithReset` with a single `BooleanInput u`, a
//! `BooleanOutput y` and a `Real duration`; there is no clear connector. `clr` is a deliberate local
//! extension carried per `_spec/03-block-library.md` (`u:B,clr:B → y:B`), and the class is a tracked
//! reference-drift item (`_spec/oce_gap_specs_v2/01-gap-inventory.md`) under an explicit hold —
//! audit it, but do not change or remove it without an owner decision.
//!
//! So do not read `"clr"` here as a CDL port name. It is the name of *our* second port, and it is
//! recorded so that documents written against this engine's interface bind correctly. A conforming
//! single-input document never reaches binding at all: the arity guard rejects it first.
//!
//! An earlier revision left it unnamed, on the principle that unfalsifiable data is what the
//! port-order audit exists to eliminate. That was the wrong trade — omission is not neutral. `u`
//! and `clr` are both `Boolean` and `clr` sorts first, so leaving it unnamed *guarantees* the
//! silent inversion this module exists to stop. And the data is not unfalsifiable after all: the
//! name is pinned to behaviour by `true_hold_with_reset_names_match_its_behaviour`, which drives
//! the port declared `clr` and requires the held output to clear.
//!
//! # What checks these names, and what does not
//!
//! `crates/oce-cxf/tests/fixture_port_order.rs` compares this table against port names derived from
//! vendored upstream Modelica source. It reaches 104 of the 108 entries here; the exceptions are
//! `TrueHoldWithReset`, above, and the three internal lowering classes. Be precise about what that
//! buys: these names were transcribed from CDL, so the comparison detects **drift** between the two
//! artifacts — it is not an independent oracle, and it would not catch a name that was wrong in
//! both places from the start.
//!
//! The names earn their keep operationally instead. Once the resolver binds by name, every fixture
//! and every conformance golden exercises them: a wrong name stops matching the document that uses
//! the real one, and the failure is loud.

/// The declared CDL port names of one block class, in upstream declaration order.
///
/// Index correspondence is the whole contract: `inputs[i]` names the port at input position `i` of
/// the same class's [`BlockSignature`](crate::BlockSignature), and likewise for `outputs`.
///
/// ```compile_fail,E0639
/// use oce_blocks::port_names::ClassPortNames;
/// fn rebuild(row: ClassPortNames) { let _ = ClassPortNames { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::port_names::ClassPortNames;
/// fn inspect(row: ClassPortNames) { let ClassPortNames { .. } = row; }
/// ```
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ClassPortNames {
    /// Canonical class path, e.g. `"CDL.Reals.PID"`.
    pub class_path: &'static str,
    /// Input port names in declaration order (index = port index).
    pub inputs: &'static [&'static str],
    /// Output port names in declaration order (index = port index).
    pub outputs: &'static [&'static str],
}

/// Sorted by `class_path`, which is how it is reviewed; lookup does not depend on the order.
static PORT_NAMES: &[ClassPortNames] = &[
    ClassPortNames {
        class_path: "CDL.Conversions.BooleanToInteger",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Conversions.BooleanToReal",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Conversions.IntegerToReal",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Conversions.RealToInteger",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Discrete.FirstOrderHold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Discrete.Sampler",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Discrete.TriggeredMax",
        inputs: &["u", "trigger"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Discrete.TriggeredMovingMean",
        inputs: &["u", "trigger"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Discrete.TriggeredSampler",
        inputs: &["u", "trigger"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Discrete.UnitDelay",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Discrete.ZeroOrderHold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Abs",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Add",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.AddParameter",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Change",
        inputs: &["u"],
        outputs: &["y", "up", "down"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Equal",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Greater",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.GreaterEqual",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.GreaterEqualThreshold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.GreaterThreshold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Less",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.LessEqual",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.LessEqualThreshold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.LessThreshold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Max",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Min",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Multiply",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.OnCounter",
        inputs: &["trigger", "reset"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Sources.Constant",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Sources.Pulse",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Stage",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Subtract",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Integers.Switch",
        inputs: &["u1", "u2", "u3"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.And",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Change",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Edge",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.FallingEdge",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Latch",
        inputs: &["u", "clr"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Nand",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Nor",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Not",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Or",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Pre",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Proof",
        inputs: &["u_s", "u_m"],
        outputs: &["yLocFal", "yLocTru"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Sources.Constant",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Sources.Pulse",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Sources.SampleTrigger",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Switch",
        inputs: &["u1", "u2", "u3"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Timer",
        inputs: &["u"],
        outputs: &["y", "passed"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.TimerAccumulating",
        inputs: &["u", "reset"],
        outputs: &["y", "passed"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Toggle",
        inputs: &["u", "clr"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.TrueDelay",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.TrueFalseHold",
        inputs: &["u"],
        outputs: &["y"],
    },
    // The one entry the vendored-source audit cannot reach: this class is absent from Buildings
    // master, so there is no `.mo` to compare against (see `logical_timing.rs`, which records the
    // CDL specification's §7.6 catalog as its oracle). Named anyway, because leaving it out is not
    // neutral — `u`/`clr` are both Boolean and `clr` sorts first, so an unnamed
    // `TrueHoldWithReset` is exactly the silent inversion this module exists to stop, and it is
    // the same shape as `Latch` and `Toggle`, which upstream spells `u`, `clr`.
    ClassPortNames {
        class_path: "CDL.Logical.TrueHoldWithReset",
        inputs: &["u", "clr"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.VariablePulse",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Logical.Xor",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Psychrometrics.DewPoint_TDryBulPhi",
        inputs: &["TDryBul", "phi"],
        outputs: &["TDewPoi"],
    },
    ClassPortNames {
        class_path: "CDL.Psychrometrics.SpecificEnthalpy_TDryBulPhi",
        inputs: &["TDryBul", "phi"],
        outputs: &["h"],
    },
    ClassPortNames {
        class_path: "CDL.Psychrometrics.WetBulb_TDryBulPhi",
        inputs: &["TDryBul", "phi"],
        outputs: &["TWetBul"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Abs",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Acos",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Add",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.AddParameter",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Asin",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Atan",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Atan2",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Average",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Cos",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Derivative",
        inputs: &["k", "T", "u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Divide",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Exp",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Greater",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.GreaterThreshold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Hysteresis",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.IntegratorWithReset",
        inputs: &["u", "y_reset_in", "trigger"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Less",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.LessThreshold",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.LimitSlewRate",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Limiter",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Line",
        inputs: &["x1", "f1", "x2", "f2", "u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Log",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Log10",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Max",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Min",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Modulo",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.MovingAverage",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Multiply",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.MultiplyByParameter",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.PID",
        inputs: &["u_s", "u_m"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.PIDWithReset",
        inputs: &["u_s", "u_m", "trigger"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Ramp",
        inputs: &["u", "active"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Round",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sin",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sources.CalendarTime",
        inputs: &[],
        outputs: &["year", "month", "day", "hour", "minute", "weekDay"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sources.CivilTime",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sources.Constant",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sources.Pulse",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sources.Ramp",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sources.Sin",
        inputs: &[],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Sqrt",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Subtract",
        inputs: &["u1", "u2"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Switch",
        inputs: &["u1", "u2", "u3"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Reals.Tan",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "CDL.Utilities.Assert",
        inputs: &["u"],
        outputs: &[],
    },
    ClassPortNames {
        class_path: "CDL.Utilities.SunRiseSet",
        inputs: &[],
        outputs: &["nextSunRise", "nextSunSet", "sunUp"],
    },
    ClassPortNames {
        class_path: "urn:oce:lowering#PassThrough.Boolean",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "urn:oce:lowering#PassThrough.Integer",
        inputs: &["u"],
        outputs: &["y"],
    },
    ClassPortNames {
        class_path: "urn:oce:lowering#PassThrough.Real",
        inputs: &["u"],
        outputs: &["y"],
    },
];

/// Fixed port names for `class_path`, or `None` when it has no fixed-name entry.
///
/// `None` is a routine answer, not an error — see the module header for the 28 classes that return
/// it and why. Linear scan, matching [`crate::lookup`]; it runs once per block instance at BUILD,
/// never on the tick.
pub fn port_names(class_path: &str) -> Option<&'static ClassPortNames> {
    PORT_NAMES.iter().find(|e| e.class_path == class_path)
}

/// Every class carrying declared port names. Ordered as authored.
pub fn all_port_names() -> &'static [ClassPortNames] {
    PORT_NAMES
}
