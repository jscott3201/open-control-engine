//! Diagnostic vocabulary for checked construction, frames, and continuation.

use super::FrameRefusal;
use crate::tick::{EvaluationFault, Pass};
use alloc::boxed::Box;
use core::fmt;
pub use oce_blocks::numeric::NumericExpression;
use oce_blocks::{
    Block,
    numeric::{NonFinite, Site},
};

/// IEEE classification at the first live non-finite observation; NaN payloads are ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumericKind {
    /// Not a number.
    Nan,
    /// Positive infinity.
    PositiveInfinity,
    /// Negative infinity.
    NegativeInfinity,
}

/// Evaluation pass in which a block's observation was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumericPass {
    /// Initial state or source output at construction.
    Seed,
    /// Occupied continuation during restore.
    StateEntry,
    /// Interval state carried over the step, before output evaluation.
    Advance,
    /// Output evaluation.
    Emit,
    /// State update.
    Update,
    /// Held inputs and interval state stored for the next frame, after every update.
    Commit,
}

/// Location within one block; expression names are interpreted with the block class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumericSite {
    /// Zero-based input port.
    Input(usize),
    /// Intermediate result on the active equation path.
    Expression(NumericExpression),
    /// Zero-based output port.
    Output(usize),
    /// Internal word N, relative to this instance, class and engine version.
    /// Diagnostic only: neither a stable field identifier nor an absolute arena address.
    InternalWord(usize),
}

impl fmt::Display for NumericSite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(port) => write!(f, "input port {port}"),
            Self::Output(port) => write!(f, "output port {port}"),
            Self::Expression(expression) => write!(f, "expression {expression}"),
            Self::InternalWord(word) => write!(f, "internal word {word}"),
        }
    }
}

/// The slot or block that first produced the refused observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumericOrigin {
    /// Supplied boundary value, after ordinary admission.
    #[non_exhaustive]
    BoundaryInput {
        /// Index in the sorted input table.
        slot: usize,
    },
    /// A firing in the executable.
    #[non_exhaustive]
    Block {
        /// Index in this executable's block table.
        index: u32,
        /// Registered CDL class path.
        class: &'static str,
        /// Phase of the observation.
        pass: NumericPass,
        /// Location within this block.
        site: NumericSite,
    },
}

/// First numeric fault in deterministic observation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NumericFault {
    /// Classification of the original value before masking.
    pub kind: NumericKind,
    /// Input slot or block firing that observed the value.
    pub origin: NumericOrigin,
}

impl fmt::Display for NumericFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            NumericKind::Nan => "NaN",
            NumericKind::PositiveInfinity => "positive infinity",
            NumericKind::NegativeInfinity => "negative infinity",
        };
        match self.origin {
            NumericOrigin::BoundaryInput { slot } => write!(f, "{kind} at boundary input {slot}"),
            NumericOrigin::Block {
                index,
                class,
                pass,
                site,
            } => {
                let pass = match pass {
                    NumericPass::Seed => "seed",
                    NumericPass::StateEntry => "state entry",
                    NumericPass::Advance => "advance",
                    NumericPass::Emit => "emit",
                    NumericPass::Update => "update",
                    NumericPass::Commit => "commit",
                };
                write!(f, "{kind} in {class} (block {index}), {pass}, {site}")
            }
        }
    }
}

impl NumericFault {
    pub(crate) fn block(blocks: &[Box<dyn Block>], fault: EvaluationFault) -> Self {
        let index = fault.block.0;
        let pass = match fault.pass {
            Pass::Seed => NumericPass::Seed,
            Pass::StateEntry => NumericPass::StateEntry,
            Pass::Advance => NumericPass::Advance,
            Pass::Emit => NumericPass::Emit,
            Pass::Update => NumericPass::Update,
            Pass::Commit => NumericPass::Commit,
        };
        let site = match fault.fault.site {
            Site::Input(port) => NumericSite::Input(port),
            Site::Output(port) => NumericSite::Output(port),
            Site::Expression(expression) => NumericSite::Expression(expression.into()),
            Site::State(word) => NumericSite::InternalWord(word),
        };
        Self {
            kind: match fault.fault.kind {
                NonFinite::Nan => NumericKind::Nan,
                NonFinite::PositiveInfinity => NumericKind::PositiveInfinity,
                NonFinite::NegativeInfinity => NumericKind::NegativeInfinity,
            },
            origin: NumericOrigin::Block {
                index,
                class: blocks[index as usize].signature().class_path,
                pass,
                site,
            },
        }
    }
}

/// Additional construction checks applied to a validated executable in checked mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CheckedLoadError {
    /// A zero-input extremum has an infinite reduction identity.
    #[non_exhaustive]
    EmptyExtremum {
        /// Executable-local instance index.
        index: u32,
        /// `CDL.Reals.MultiMin` or `CDL.Reals.MultiMax`.
        class: &'static str,
    },
    /// Candidate arenas or warning storage could not be sized or reserved.
    #[non_exhaustive]
    Reservation,
    /// Non-finite initialized state or source firing.
    #[non_exhaustive]
    Numeric {
        /// The first non-finite value.
        source: NumericFault,
    },
}

impl fmt::Display for CheckedLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyExtremum { index, class } => {
                write!(f, "{class} (block {index}) has no inputs")
            }
            Self::Reservation => f.write_str("could not reserve checked execution storage"),
            Self::Numeric { source } => source.fmt(f),
        }
    }
}

/// Refusal of a checked frame. No refused attempt publishes state or warnings.
#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub enum CheckedFrameError {
    /// Ordinary frame admission failed before numeric observation.
    #[non_exhaustive]
    Admission {
        /// The refusal of the regular driver.
        source: FrameRefusal,
    },
    /// First live non-finite value. A corrected frame can retry at the same time, with one
    /// exception. A block that integrates the input held since the last accepted frame can
    /// overflow over the interval that ends at this one. The frame's own inputs have no part in
    /// that, so this time and every later one are refused, whatever the inputs, unless the frame
    /// resets the block. A frame at the last accepted time replaces a held input that comes from
    /// host inputs alone. Where that does not help, go back to a state from before the block held
    /// that input, or start fresh.
    #[non_exhaustive]
    Numeric {
        /// The first non-finite value.
        source: NumericFault,
    },
    /// A custom emitter exceeded the registry-derived reservation.
    #[non_exhaustive]
    WarningStorage,
    /// The reserved workspace does not belong to this live state or its arena sizes differ.
    #[non_exhaustive]
    CandidateMismatch,
}

impl From<FrameRefusal> for CheckedFrameError {
    fn from(refusal: FrameRefusal) -> Self {
        Self::Admission { source: refusal }
    }
}

#[cfg(feature = "std")]
impl fmt::Display for CheckedFrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Admission { source } => source.fmt(f),
            Self::Numeric { source } => source.fmt(f),
            Self::WarningStorage => f.write_str("checked frame exceeded its warning reservation"),
            Self::CandidateMismatch => {
                f.write_str("checked candidate does not match the live state")
            }
        }
    }
}
