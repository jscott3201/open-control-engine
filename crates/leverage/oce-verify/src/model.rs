//! What a loaded vector set holds: scenarios, their inputs and their expectations.
//!
//! Every type here is built only by a load ([`crate::VectorSet::from_json_bytes`]), so the rules
//! of the format hold by construction: names are not empty, a step list starts at `t = 0`,
//! increases strictly and never passes the horizon, a window lies inside the clock and holds at
//! least one tick, and a diagnostic instant is a tick. Names are kept as written: resolving them
//! against a sequence's inputs, outputs and parameters, and typing each value by what it lands
//! on, is the binder's work.
//!
//! Maps are held sorted by their keys' UTF-8 bytes, the order the canonical form writes; lists
//! (scenarios, steps, expectations) keep file order.

use crate::envelope::Tolerances;
use crate::number::{Literal, Number};

/// One parameter edit: a parameter path, as written, and the value to set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub(crate) path: String,
    pub(crate) value: Literal,
}

impl Parameter {
    /// The parameter path as written: a canonical path, or a suffix of one. Never empty.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The value as written.
    #[must_use]
    pub fn value(&self) -> Literal {
        self.value
    }
}

/// One mutant the set lists: the path of its CXF document, relative to the vector file, and what
/// it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mutant {
    pub(crate) path: String,
    pub(crate) description: Option<String>,
}

impl Mutant {
    /// The path as written: `/`-separated, inside the vector file's directory, with no empty,
    /// `.` or `..` segment and no backslash; unique in its set. A run is handed each mutant's
    /// bytes under this path ([`crate::VectorInputs::with_mutants`]).
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The description, when the set gives one.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
}

/// One step of an input: from `time_s()` on, the input holds `value()` (zero-order hold).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub(crate) t: Number,
    pub(crate) value: Literal,
}

impl Step {
    /// The time in seconds from which the value holds: finite, not negative, at most the
    /// horizon. It need not be a tick; it takes effect at the first tick at or after it.
    #[must_use]
    pub fn time_s(&self) -> f64 {
        self.t.seconds()
    }

    /// The value held, as written.
    #[must_use]
    pub fn value(&self) -> Literal {
        self.value
    }
}

/// How an input was written: one value, or a list of steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// A constant: one step at `t = 0`, held inline so a set of many constants allocates nothing
    /// per input.
    Constant(Step),
    /// A step list, in time order; never empty.
    Steps(Vec<Step>),
}

/// What one input holds over the clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub(crate) name: String,
    pub(crate) held: Held,
}

impl Input {
    /// The input name as written: a canonical path, or a suffix of one. Never empty.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The steps, in time order: at least one, the first at `t = 0`, each later one strictly
    /// after the one before it, none after the horizon. A constant is one step at `t = 0`.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        match &self.held {
            Held::Constant(step) => std::slice::from_ref(step),
            Held::Steps(steps) => steps,
        }
    }

    /// Whether the set writes this input as a constant rather than as a step list. The two mean
    /// the same schedule when the list has one step; the canonical form keeps the spelling.
    #[must_use]
    pub fn is_constant(&self) -> bool {
        matches!(self.held, Held::Constant(_))
    }
}

/// One step of a tolerance window's expected signal: from `time_s()` on, the signal holds
/// `value()` (zero-order hold).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfStep {
    pub(crate) t: Number,
    pub(crate) value: Number,
}

impl OfStep {
    /// The time in seconds from which the value holds: the window's `from_s` for the first
    /// step, each later one after the one before it, none after the window's `to_s`. It need not
    /// be a tick; it takes effect at the first tick at or after it.
    #[must_use]
    pub fn time_s(&self) -> f64 {
        self.t.seconds()
    }

    /// The value held, as written: a number.
    #[must_use]
    pub fn value(&self) -> Literal {
        Literal::from(self.value)
    }
}

/// How a tolerance window's expected signal was written: one number, or a list of steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OfHeld {
    /// One number at every tick: one step at the window's `from_s`.
    Constant(OfStep),
    /// A step list, in time order; never empty.
    Steps(Vec<OfStep>),
}

/// A tolerance window's `within` and `of`: the tolerances its envelope is built with and the
/// expected signal it is built around (vectors note decisions 38 to 40).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Within {
    /// The tolerance names the file wrote, in byte order, each with its number as written.
    pub(crate) written: Vec<(&'static str, Number)>,
    pub(crate) of: OfHeld,
}

impl Within {
    /// The six tolerances, an absent name zero. Every one is finite and not negative, and
    /// `ltolx` is at most 1; a written `-0` or `-0.0` reads as zero.
    #[must_use]
    pub fn tolerances(&self) -> Tolerances {
        let mut tolerances = Tolerances::ZERO;
        for (name, number) in &self.written {
            let value = number.seconds();
            match *name {
                "atolx" => tolerances.atolx = value,
                "atoly" => tolerances.atoly = value,
                "ltolx" => tolerances.ltolx = value,
                "ltoly" => tolerances.ltoly = value,
                "rtolx" => tolerances.rtolx = value,
                "rtoly" => tolerances.rtoly = value,
                // The reader admits the six names only.
                _ => {}
            }
        }
        tolerances
    }

    /// The tolerance names the file wrote, in byte order: at least one of `atolx`, `atoly`,
    /// `ltolx`, `ltoly`, `rtolx` and `rtoly`.
    pub fn names(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.written.iter().map(|(name, _)| *name)
    }

    /// The expected signal's steps, in time order: at least one, the first at the window's
    /// `from_s`. A number is one step at `from_s`.
    #[must_use]
    pub fn of(&self) -> &[OfStep] {
        match &self.of {
            OfHeld::Constant(step) => std::slice::from_ref(step),
            OfHeld::Steps(steps) => steps,
        }
    }

    /// Whether the set writes `of` as one number rather than as a step list.
    #[must_use]
    pub fn of_is_constant(&self) -> bool {
        matches!(self.of, OfHeld::Constant(_))
    }
}

/// What a window checks at each of its ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    /// `equals`: the output equals the value exactly.
    Equals(Literal),
    /// `within` and `of`: the output lies inside the envelope.
    Within(Box<Within>),
}

/// A window expectation over the ticks from `first_tick()` to `last_tick()`: either the output
/// equals `equals()` exactly at each tick, or it lies inside the envelope built around
/// `within()`'s expected signal; in both, a tick counts only where every `when()` signal is
/// true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub(crate) output: String,
    pub(crate) from: Number,
    pub(crate) to: Number,
    pub(crate) check: Check,
    pub(crate) when: Vec<String>,
    pub(crate) first_tick: u64,
    pub(crate) last_tick: u64,
}

impl Window {
    /// The output name as written: a canonical path, or a suffix of one. Never empty.
    #[must_use]
    pub fn output(&self) -> &str {
        &self.output
    }

    /// The first second of the window: not negative, at most `to_s()`.
    #[must_use]
    pub fn from_s(&self) -> f64 {
        self.from.seconds()
    }

    /// The last second of the window, included: at most the horizon.
    #[must_use]
    pub fn to_s(&self) -> f64 {
        self.to.seconds()
    }

    /// The expected value of an exact window, as written; `None` for a tolerance window. The
    /// comparison is exact; a Real compares by its bits.
    #[must_use]
    pub fn equals(&self) -> Option<Literal> {
        match &self.check {
            Check::Equals(literal) => Some(*literal),
            Check::Within(_) => None,
        }
    }

    /// The tolerances and the expected signal of a tolerance window; `None` for an exact one.
    #[must_use]
    pub fn within(&self) -> Option<&Within> {
        match &self.check {
            Check::Equals(_) => None,
            Check::Within(within) => Some(within),
        }
    }

    /// The names of the window's mask, as written and in file order: 1 to 16 Boolean inputs or
    /// outputs, or none when the window has no `when`.
    #[must_use]
    pub fn when(&self) -> &[String] {
        &self.when
    }

    /// The first tick in the window: the first `k` with `from_s() <= k * step_s`.
    #[must_use]
    pub fn first_tick(&self) -> u64 {
        self.first_tick
    }

    /// The last tick in the window: the last `k` with `k * step_s <= to_s()`. Never before
    /// `first_tick()`: a window that holds no tick does not load.
    #[must_use]
    pub fn last_tick(&self) -> u64 {
        self.last_tick
    }
}

/// A one-to-one warning expectation at a tick: class and cause, optionally narrowed by
/// exact authored instance IRI and exact message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticInstant {
    pub(crate) code: oce_api::RuntimeWarningCode,
    pub(crate) instance_path: Option<String>,
    pub(crate) block: String,
    pub(crate) message: Option<String>,
    pub(crate) at: Number,
    pub(crate) tick: u64,
}

impl DiagnosticInstant {
    /// The required warning cause.
    #[must_use]
    pub fn code(&self) -> oce_api::RuntimeWarningCode {
        self.code
    }

    /// Exact authored IRI, if requested. A row without a resolved path cannot match it.
    #[must_use]
    pub fn instance_path(&self) -> Option<&str> {
        self.instance_path.as_deref()
    }

    /// The class path of the block that warns (`CDL.Utilities.Assert`): a class, not an
    /// instance. Never empty.
    #[must_use]
    pub fn block(&self) -> &str {
        &self.block
    }

    /// The message to match byte for byte, when the set gives one.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// The time of the frame in seconds: exactly `tick() as f64 * step_s`.
    #[must_use]
    pub fn at_s(&self) -> f64 {
        self.at.seconds()
    }

    /// The tick of the frame.
    #[must_use]
    pub fn tick(&self) -> u64 {
        self.tick
    }
}

/// One expectation of a scenario, in one of the format's two forms.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expectation {
    /// An output equals a value, or lies inside an envelope, over a window of ticks.
    Window(Window),
    /// A diagnostic is emitted at one tick.
    Diagnostic(DiagnosticInstant),
}

/// One scenario: what every input holds over the clock, and what is expected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scenario {
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) params: Option<Vec<Parameter>>,
    pub(crate) inputs: Vec<Input>,
    pub(crate) expectations: Vec<Expectation>,
}

impl Scenario {
    /// The scenario name: not empty, unique in its set.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The description, when the set gives one.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// The scenario's own parameter edits, sorted by path bytes, as written and unresolved;
    /// `None` when the scenario has no `params` key (an empty map is `Some` and empty). They
    /// override the set's edits by resolved path once bound.
    #[must_use]
    pub fn params(&self) -> Option<&[Parameter]> {
        self.params.as_deref()
    }

    /// The inputs, sorted by name bytes; no name repeats.
    #[must_use]
    pub fn inputs(&self) -> &[Input] {
        &self.inputs
    }

    /// The expectations, in file order. May be empty: such a scenario checks nothing.
    #[must_use]
    pub fn expectations(&self) -> &[Expectation] {
        &self.expectations
    }
}
