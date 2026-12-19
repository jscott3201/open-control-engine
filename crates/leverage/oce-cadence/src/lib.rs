#![forbid(unsafe_code)]
#![no_std]
//! Nominal frame instants for a host that runs Open Control Engine frames on a schedule (design
//! note `docs/design/frame-cadence.md`, issue #1190).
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
//! ```
//! use oce_cadence::{Cadence, Slot, seconds_from_nanos};
//!
//! // A poll each minute, for a year of model time from the start of the run.
//! let cadence = Cadence::new(0.0, 60.0, 366.0 * 86_400.0)?;
//!
//! // The loop woke 1.25 s late for frame 2. Its clock counts nanoseconds from the run origin.
//! let reading = seconds_from_nanos(121_250_000_000);
//! let time = match cadence.locate(reading)? {
//!     // Stamp the frame with the instant, so the 1.25 s never reach the engine.
//!     Slot::OnTime { instant, .. } => instant,
//!     // Not on time: run the frame anyway, at its own reading.
//!     Slot::Between { .. } => reading,
//! };
//! assert_eq!(time, 120.0);
//! assert_eq!(cadence.instant(2)?, 120.0);
//! # Ok::<(), oce_cadence::CadenceError>(())
//! ```
//!
//! The crate reads no clock, allocates nothing and depends on nothing, so firmware can link it.
//! Every check that could go wrong later is made when a [`Cadence`] is built: after that, no time
//! from the start of the first window to the horizon is refused.

mod cadence;
mod nanos;

/// Compiles and runs the README's example with the doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExample;

pub use cadence::{Cadence, CadenceError, Slot, Tolerance};
pub use nanos::seconds_from_nanos;
