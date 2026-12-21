#![forbid(unsafe_code)]
#![no_std]
//! Nominal frame instants and the frame-continuity flag for a host that runs Open Control Engine
//! frames on a schedule (design note `docs/design/frame-cadence.md`, issues #1190 and #1239).
//!
//! The engine takes the model time of each frame from its host. Blocks that sample on a period
//! are exact when that time is the instant the host meant, not the moment its loop woke up. A
//! [`Cadence`] holds the schedule, `t0 + k * period`, and gives both directions:
//!
//! - [`Cadence::instant`] is the time of frame `k`, for a host that counts its frames: a
//!   simulation, a replay or a hard real-time loop.
//! - [`Cadence::locate`] says which instant a clock reading belongs to, for a host whose frames
//!   can be late. On time means within the [`Tolerance`] of the instant, a quarter of the period
//!   unless the host chooses another.
//!
//! A rule that must know whether an observation was lost reads a Boolean input, frame continuity.
//! [`FrameContinuity`] computes it for one engine and one [`Schedule`], a [`Cadence`] or a
//! [`MaxGap`]: true when nothing was missed since the previous accepted frame, and false whenever
//! it cannot decide. What it cannot see, the host [reports](FrameContinuity::report). A host whose
//! stamping clock can be set finds a loss of time with [`ClockCheck`].
//!
//! ```
//! use oce_cadence::{Cadence, Slot, seconds_from_nanos};
//!
//! // A poll each minute from the start of the run. The horizon is 100 years, far beyond it.
//! let cadence = Cadence::new(0.0, 60.0, 100.0 * 366.0 * 86_400.0)?;
//!
//! // The loop woke 1.25 s late for frame 2. Its clock counts nanoseconds from the run origin.
//! let reading = seconds_from_nanos(121_250_000_000);
//! let (time, alarm) = match cadence.locate(reading) {
//!     // Stamp the frame with the instant, so the 1.25 s never reach the engine.
//!     Ok(Slot::OnTime { instant, .. }) => (instant, None),
//!     // Not on time: run the frame anyway, at its own reading.
//!     Ok(Slot::Between { .. }) => (reading, None),
//!     // The cadence does not describe this host any more: run the frame, and raise an alarm.
//!     Err(error) => (reading, Some(error)),
//! };
//! assert_eq!((time, alarm), (120.0, None));
//! assert_eq!(cadence.instant(2)?, 120.0);
//! # Ok::<(), oce_cadence::CadenceError>(())
//! ```
//!
//! The crate reads no clock, allocates nothing and depends on nothing, so firmware can link it.
//! Every check that could go wrong later is made when a [`Cadence`] is built: after that, no time
//! from the start of the first window to the end of the last is refused.

mod breaks;
mod cadence;
mod clock_check;
mod continuity;
mod max_gap;
mod nanos;

/// Compiles and runs the README's example with the doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExample;

pub use breaks::{Break, Breaks};
pub use cadence::{Cadence, CadenceError, Slot, Tolerance};
pub use clock_check::ClockCheck;
pub use continuity::{
    ContinuityError, EngineMarks, FrameContinuity, Reason, Schedule, Token, Verdict,
};
pub use max_gap::MaxGap;
pub use nanos::seconds_from_nanos;
