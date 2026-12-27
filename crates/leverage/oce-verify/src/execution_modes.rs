//! What a receipt says about execution modes: which ones ran, and how the Checked run of each
//! scenario went (vectors note, "Both execution modes"; issue #1279).
//!
//! Reference execution keeps a NaN or an infinity and goes on; Checked execution, the facade's
//! default and so what a host runs, refuses a frame at the first live one. A vector run replays
//! every scenario in both. The comparison with the expectations is made on the Reference trace;
//! the Checked run says whether a host would accept the same frames.
//!
//! Nothing here can be claimed: both types are read off the traces of the runs, by the execution
//! mode that replay recorded from the engine that produced the rows.

use std::fmt;

use oce_api::{ExecutionMode, NumericKind, NumericOrigin, NumericPass, NumericSite};
use oce_replay::{EngineRefusal, NumericRefusal, RefusalCause, RefusalRow, Trace};

use crate::canonical::Json;
use crate::receipt::FrameCounts;
use crate::receipt_json::{count, entry, frames, time};
use crate::refusal_classes::engine_refusal_class;

/// The spelling of an execution mode in a receipt: `reference` or `checked`, as `oce replay`
/// spells them.
#[must_use]
pub const fn execution_mode_name(mode: ExecutionMode) -> &'static str {
    match mode {
        ExecutionMode::Reference => "reference",
        ExecutionMode::Checked => "checked",
        // The facade's enum is non-exhaustive: a mode this crate does not know is never written
        // as one it does.
        _ => "unknown",
    }
}

/// The execution modes the subject's frames ran in: the header's `execution_modes`. Mutants run in
/// Reference execution alone and are not counted here.
///
/// For a vector set, the modes that **every** scenario was replayed in, Reference first; empty for
/// a set with no scenario, which ran nothing. For a commissioning receipt, `reference` alone.
/// Only a run makes one, from the mode each of its traces recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecutionModes(Vec<ExecutionMode>);

impl ExecutionModes {
    /// The modes `traces` ran in, each once, in the order given.
    pub(crate) fn of(traces: &[&Trace]) -> Self {
        let mut modes = Vec::with_capacity(traces.len());
        for trace in traces {
            let mode = trace.meta().execution_mode;
            if !modes.contains(&mode) {
                modes.push(mode);
            }
        }
        Self(modes)
    }

    /// The modes in both, in this one's order.
    pub(crate) fn common(mut self, other: &Self) -> Self {
        self.0.retain(|mode| other.0.contains(mode));
        self
    }

    /// The modes, in the receipt's order.
    #[must_use]
    pub fn as_slice(&self) -> &[ExecutionMode] {
        &self.0
    }

    /// Whether the receipt covers `mode`.
    #[must_use]
    pub fn contains(&self, mode: ExecutionMode) -> bool {
        self.0.contains(&mode)
    }
}

/// One scenario's run in Checked execution: how far a host with the default mode would get.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct CheckedRun {
    /// The Checked run's frames. A refusal stops the run, so `refused` is at most one and the
    /// ticks after it were not tried.
    pub frames: FrameCounts,
    /// The refused frame, when there was one. It fails the scenario.
    pub refusal: Option<CheckedRefusal>,
}

impl CheckedRun {
    /// The record of `trace`; `None` when another mode than Checked produced it, so a Reference
    /// trace can never be written down as a Checked run.
    pub(crate) fn of(trace: &Trace) -> Option<Self> {
        if trace.meta().execution_mode != ExecutionMode::Checked {
            return None;
        }
        Some(Self {
            frames: crate::run::frame_counts(trace),
            refusal: trace
                .refusals()
                .first()
                .and_then(|row| CheckedRefusal::of(trace, row)),
        })
    }
}

/// The frame Checked execution refused, and what it saw there.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct CheckedRefusal {
    /// The refused tick's time, seconds.
    pub t: f64,
    /// The refused tick, counted from zero.
    pub tick: u64,
    /// The class of the refusal ([`crate::engine_refusal_class`]): `numeric` for a
    /// non-finite value, or the class of a refusal both modes make (`input-domain`).
    pub refusal: EngineRefusal,
    /// The first live non-finite value, for the class `numeric`.
    pub numeric: Option<NumericRefusal>,
}

impl CheckedRefusal {
    /// The refusal in `row` of `trace`; `None` for a frame that the engine did not refuse.
    ///
    /// No scenario passes on that `None`. [`crate::run::stop_outcome`] ends the run with an error
    /// for each cause but the engine's, one without a name here included, before a record is made;
    /// and a refused frame fails its scenario by `frames.refused` alone.
    fn of(trace: &Trace, row: &RefusalRow) -> Option<Self> {
        let (refusal, numeric) = match &row.cause {
            RefusalCause::Engine {
                refusal, numeric, ..
            } => (refusal, numeric),
            RefusalCause::MissingInput { .. } => return None,
            _ => return None,
        };
        Some(Self {
            t: *trace.times().get(usize::try_from(row.frame).ok()?)?,
            tick: row.frame,
            refusal: *refusal,
            numeric: numeric.clone(),
        })
    }

    fn origin(&self) -> Option<NumericOrigin> {
        self.numeric.as_ref().map(|numeric| numeric.fault.origin)
    }

    /// The authored IRI of the refusing block, or the canonical path of a refused boundary input,
    /// when the engine has one.
    #[must_use]
    pub fn subject(&self) -> Option<&str> {
        self.numeric.as_ref()?.subject.as_deref()
    }

    /// The class path of the block that saw the value (`CDL.Reals.Divide`).
    #[must_use]
    pub fn block(&self) -> Option<&'static str> {
        match self.origin()? {
            NumericOrigin::Block { class, .. } => Some(class),
            _ => None,
        }
    }

    /// That block's index in the executable.
    #[must_use]
    pub fn block_index(&self) -> Option<u32> {
        match self.origin()? {
            NumericOrigin::Block { index, .. } => Some(index),
            _ => None,
        }
    }

    /// The value seen: `nan`, `positive-infinity` or `negative-infinity`.
    #[must_use]
    pub fn value(&self) -> Option<&'static str> {
        Some(match self.numeric.as_ref()?.fault.kind {
            NumericKind::Nan => "nan",
            NumericKind::PositiveInfinity => "positive-infinity",
            NumericKind::NegativeInfinity => "negative-infinity",
            _ => "non-finite",
        })
    }

    /// The evaluation pass that saw it: `seed`, `state-entry`, `advance`, `emit`, `update` or
    /// `commit`.
    #[must_use]
    pub fn pass(&self) -> Option<&'static str> {
        match self.origin()? {
            NumericOrigin::Block { pass, .. } => Some(match pass {
                NumericPass::Seed => "seed",
                NumericPass::StateEntry => "state-entry",
                NumericPass::Advance => "advance",
                NumericPass::Emit => "emit",
                NumericPass::Update => "update",
                NumericPass::Commit => "commit",
                _ => "unknown",
            }),
            _ => None,
        }
    }

    /// Where in the block: `input port N`, `output port N`, `expression <name>` or
    /// `internal word N`, ports and words counted from zero; `boundary input N` for a refused
    /// boundary value. The same words as the engine's own message.
    #[must_use]
    pub fn site(&self) -> Option<String> {
        Some(match self.origin()? {
            NumericOrigin::BoundaryInput { slot, .. } => format!("boundary input {slot}"),
            NumericOrigin::Block { site, .. } => match site {
                NumericSite::Input(port) => format!("input port {port}"),
                NumericSite::Output(port) => format!("output port {port}"),
                NumericSite::Expression(name) => format!("expression {}", name.as_str()),
                NumericSite::InternalWord(word) => format!("internal word {word}"),
                other => other.to_string(),
            },
            _ => return None,
        })
    }
}

impl fmt::Display for CheckedRefusal {
    /// One line for people: `t = 180 s (tick 3), numeric: positive-infinity at
    /// urn:x#top.ratio, CDL.Reals.Divide (block 4), emit, output port 0`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "t = {} s (tick {}), {}",
            self.t,
            self.tick,
            engine_refusal_class(self.refusal)
        )?;
        let Some(value) = self.value() else {
            return Ok(());
        };
        write!(f, ": {value}")?;
        if let Some(subject) = self.subject() {
            write!(f, " at {subject}")?;
        }
        if let (Some(block), Some(index)) = (self.block(), self.block_index()) {
            write!(f, ", {block} (block {index})")?;
        }
        for part in [self.pass().map(str::to_owned), self.site()]
            .into_iter()
            .flatten()
        {
            write!(f, ", {part}")?;
        }
        Ok(())
    }
}

/// The header's `execution_modes`.
pub(crate) fn modes_json(modes: &ExecutionModes) -> Json {
    Json::List(
        modes
            .as_slice()
            .iter()
            .map(|mode| Json::str(execution_mode_name(*mode)))
            .collect(),
    )
}

/// A scenario's `checked`: the frames and, when one was refused, the `refusal`.
pub(crate) fn checked_json(run: &CheckedRun) -> Json {
    let mut entries = vec![entry("frames", frames(&run.frames))];
    if let Some(refusal) = &run.refusal {
        entries.push(entry("refusal", refusal_json(refusal)));
    }
    Json::object(entries)
}

/// The refused frame, each fact about a non-finite value left out when the engine gave none.
fn refusal_json(refusal: &CheckedRefusal) -> Json {
    let mut entries = vec![
        entry("t", time(refusal.t)),
        entry("tick", count(refusal.tick)),
        entry("refusal", Json::str(engine_refusal_class(refusal.refusal))),
    ];
    if let Some(index) = refusal.block_index() {
        entries.push(entry("block_index", count(u64::from(index))));
    }
    let site = refusal.site();
    for (key, text) in [
        ("subject", refusal.subject()),
        ("block", refusal.block()),
        ("value", refusal.value()),
        ("pass", refusal.pass()),
        ("site", site.as_deref()),
    ] {
        if let Some(text) = text {
            entries.push(entry(key, Json::str(text)));
        }
    }
    Json::object(entries)
}

#[cfg(test)]
#[path = "execution_modes_tests.rs"]
mod tests;
