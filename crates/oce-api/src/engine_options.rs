//! What a host fixes about an engine before its first load: the execution mode, and how often it
//! runs frames.

use oce_blocks::FramePeriod;

use crate::{Engine, ExecutionMode};

/// The settings [`Engine::with_options`] fixes for the life of an engine.
///
/// They belong to the engine and not to a load, so every load, every [`Engine::resume`] with edits
/// and every child of a run seed uses them. The default is what [`Engine::new`] takes: Checked
/// execution and no declared period. More settings can follow, so a host changes the ones it wants
/// on a default.
///
/// ```
/// use oce_api::{Engine, EngineOptions, FramePeriod};
///
/// # fn main() -> Result<(), oce_api::FramePeriodError> {
/// // This host runs a frame every minute.
/// let mut options = EngineOptions::default();
/// options.frame_period = Some(FramePeriod::from_seconds(60.0)?);
/// let engine = Engine::with_options(options);
/// assert_eq!(engine.declared_frame_period().map(FramePeriod::seconds), Some(60.0));
/// # Ok(())
/// # }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineOptions {
    /// The numeric contract of every frame.
    pub execution_mode: ExecutionMode,
    /// The time between two frames that the host plans, or `None` to declare nothing.
    ///
    /// Moving windows (`CDL.Reals.MovingAverage`) then keep the history this period needs instead
    /// of what a host with a frame every second would need. A window of 30 minutes at one frame a
    /// minute takes 136 state words instead of 7,214. Nothing else about a program changes.
    ///
    /// It is a promise by the host that nothing checks. While every two consecutive gaps between
    /// frames together last at least one period, every output is bit for bit that of an engine
    /// without one. So a late frame, a skipped one and a single early one change nothing. When the
    /// frames come closer than that, a window joins its two latest history points: it still spans
    /// its whole length, its output can be off by a small part of the input's range, and it reports
    /// [`crate::RuntimeWarningCode::MovingAverageCoalesced`] once in a run, at the first join. A
    /// period shorter than the real one costs memory only.
    ///
    /// A snapshot, a checkpoint and a compiled-schedule blob each carry the period, and each is
    /// taken only for the same one, bit for bit. A host that declares its period later, or changes
    /// it, starts every program cold once.
    pub frame_period: Option<FramePeriod>,
}

impl Engine {
    /// Construct an empty engine with these settings and no model loaded. Never panics.
    ///
    /// [`Self::new`] is this call with the default settings.
    #[must_use]
    pub fn with_options(options: EngineOptions) -> Self {
        let EngineOptions {
            execution_mode,
            frame_period,
        } = options;
        Self {
            frame_period,
            ..Self::empty(execution_mode)
        }
    }

    /// The frame period this engine was constructed for, `None` when its host declared none. It is
    /// known before the first load and never changes.
    ///
    /// A window's warning says that frames came closer than the declared period allows, without
    /// the number. This is the number.
    #[must_use]
    pub fn declared_frame_period(&self) -> Option<FramePeriod> {
        self.frame_period
    }
}
