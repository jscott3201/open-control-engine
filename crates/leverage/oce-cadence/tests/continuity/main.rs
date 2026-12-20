//! The test oracle of the frame-cadence note (`docs/design/frame-cadence.md`).
//!
//! - [`windows`] and [`rules`] are the note's rules, written to be read beside it.
//! - [`beside`] runs the crate's tracker beside that reference one and holds every answer of the
//!   two equal.
//! - [`oracle`] judges a history from what really happened. It shares nothing with the rules.
//! - [`script`] and [`host`] are a simulated host that keeps, or neglects, the duties the note
//!   gives it.
//! - [`generate`] makes random hosts and histories and shrinks what it finds.
//!
//! The property: under the host's duties, a flag never reads true when the oracle says that
//! something was lost. The tests are in [`properties`], with the sequences of the note's reviews
//! in [`reviews`], what only the host can see in [`limits`], a replaced engine and the seed of
//! its tracker in [`seeding`], and the schedules themselves in [`schedules`]. [`verdict_golden`]
//! pins a table of verdicts byte for byte.

// A negated comparison is how a rule must succeed: a NaN makes it fail.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod beside;
mod generate;
mod host;
mod limits;
mod oracle;
mod properties;
mod reviews;
mod rules;
mod schedules;
mod script;
mod seeding;
mod verdict_golden;
mod windows;
