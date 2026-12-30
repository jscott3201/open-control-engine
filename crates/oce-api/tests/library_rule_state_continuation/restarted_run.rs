//! A run that a test restarts at points of its own.
//!
//! The scenario sweeps restart every Library scenario at every tick. The runs that a module adds to
//! them are [`Run`] values, because each has two readers: its own restart test, and `state_words`,
//! which damages the captures at the same points.

use super::*;

/// A clock that did not start at zero: one day, a sample instant of every rule here.
pub(super) const LATE_START: f64 = 86_400.0;

/// One run beside the scenario sweeps, and where its test restarts it.
pub(super) struct Run {
    pub(super) rule: Rule,
    pub(super) scenario: Scenario,
    /// The ticks after which Run B restarts, each in a continuation of its own.
    pub(super) points: Vec<u64>,
}

impl Run {
    pub(super) fn restarted_at_every_tick(rule: Rule, scenario: Scenario) -> Self {
        let points = (0..scenario.ticks).collect();
        Self {
            rule,
            scenario,
            points,
        }
    }

    /// Restart at every point, each time into a freshly loaded rule, and return Run A.
    pub(super) fn assert_restarts(&self) -> Vec<Row> {
        let a = uninterrupted(&self.rule, &self.scenario);
        for point in &self.points {
            let fresh = || load(&self.rule);
            assert_single_restart(fresh, &self.rule, &self.scenario, &a, Some(*point));
        }
        a
    }
}
