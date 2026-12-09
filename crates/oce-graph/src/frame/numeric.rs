//! Diagnostic vocabulary for checked construction, frames, and continuation.

use super::FrameRefusal;
use crate::tick::{EvaluationFault, Pass};
use alloc::boxed::Box;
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
    /// Output evaluation.
    Emit,
    /// State update.
    Update,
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

/// The slot or block that first produced the refused observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumericOrigin {
    /// Supplied boundary value, after ordinary admission.
    BoundaryInput {
        /// Index in the sorted input table.
        slot: usize,
    },
    /// A firing in the executable.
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

impl NumericFault {
    pub(crate) fn block(blocks: &[Box<dyn Block>], fault: EvaluationFault) -> Self {
        let index = fault.block.0;
        let pass = match fault.pass {
            Pass::Seed => NumericPass::Seed,
            Pass::StateEntry => NumericPass::StateEntry,
            Pass::Emit => NumericPass::Emit,
            Pass::Update => NumericPass::Update,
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
    EmptyExtremum {
        /// Executable-local instance index.
        index: u32,
        /// `CDL.Reals.MultiMin` or `CDL.Reals.MultiMax`.
        class: &'static str,
    },
    /// Candidate arenas or warning storage could not be sized or reserved.
    Reservation,
    /// Non-finite initialized state or source firing.
    Numeric(NumericFault),
}

/// Refusal of a checked frame. No refused attempt publishes state or warnings.
#[derive(Debug, PartialEq)]
pub enum CheckedFrameError {
    /// Ordinary frame admission failed before numeric observation.
    Admission(FrameRefusal),
    /// First live non-finite value. A corrected frame can retry at the same time.
    Numeric(NumericFault),
    /// A custom emitter exceeded the registry-derived reservation.
    WarningStorage,
}
