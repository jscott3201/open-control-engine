//! A tracker beside a stand-in for the engine's clock, for sequences of frame times in seconds.

use oce_cadence::{ContinuityError, EngineMarks, FrameContinuity, Schedule, Verdict};

/// A tracker and the last frame time of the engine it serves.
pub struct Rig {
    pub tracker: FrameContinuity,
    /// What `Engine::last_frame_time` would read.
    pub last_frame_time: Option<f64>,
}

impl Rig {
    /// A new tracker over an engine that has run no frame.
    pub fn new(schedule: impl Into<Schedule>) -> Self {
        Self::over(schedule, None)
    }

    /// A new tracker over an engine whose last accepted frame ran at `last_frame_time`.
    pub fn over(schedule: impl Into<Schedule>, last_frame_time: Option<f64>) -> Self {
        Self {
            tracker: FrameContinuity::new(schedule.into()),
            last_frame_time,
        }
    }

    /// The marks and the verdict, with no frame run.
    pub fn verdict(&mut self, time: f64) -> Result<Verdict, ContinuityError> {
        self.tracker
            .verdict(time, EngineMarks::new(self.last_frame_time))
    }

    /// The engine runs a frame at `time` unless it lies before its last one, as the facade does.
    pub fn execute(&mut self, time: f64) -> bool {
        let accepted = time.is_finite() && self.last_frame_time.is_none_or(|last| last <= time);
        if accepted {
            self.last_frame_time = Some(time);
        }
        accepted
    }

    /// One whole frame as the host loop runs it: marks, flag, execution, and the accept when the
    /// engine took the frame. Returns the flag.
    pub fn frame(&mut self, time: f64) -> bool {
        let (flag, token) = self
            .tracker
            .flag(time, EngineMarks::new(self.last_frame_time));
        if self.execute(time)
            && let Some(token) = token
        {
            self.tracker.accept(token).unwrap();
        }
        flag
    }

    /// Several whole frames.
    pub fn run(&mut self, times: &[f64]) -> Vec<bool> {
        times.iter().map(|&time| self.frame(time)).collect()
    }
}
