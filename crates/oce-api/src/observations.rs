//! Latest-state inspection and warning collection for complete-frame execution.

use std::cell::RefCell;

use oce_blocks::Diagnostics;
use oce_model::Value;

use crate::{Engine, OcError};

/// An owned warning emitted during a completed frame, not an equipment interlock.
///
/// ```compile_fail,E0639
/// use oce_api::AssertEvent;
/// fn rebuild(row: AssertEvent) { let _ = AssertEvent { ..row }; }
/// ```
///
/// ```
/// use oce_api::AssertEvent;
/// fn inspect(row: AssertEvent) { let AssertEvent { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct AssertEvent {
    /// Producer class path.
    pub block: String,
    /// Dense block index in the executable that emitted this warning.
    pub block_index: u32,
    /// Stable cause supplied by the emitting branch.
    pub code: crate::RuntimeWarningCode,
    /// Producer display text (`message` for CDL Assert).
    pub message: String,
    /// Model time in seconds at which the warning was emitted.
    pub t: f64,
    /// Advisory severity; execution continues.
    pub level: AssertLevel,
}

macro_rules! assert_level_encodings {
    ($($(#[$attr:meta])* $level:ident => ($tag:literal, $text:literal)),+ $(,)?) => {
        /// Supported warning-only severity; not Modelica AssertionLevel or a safety interlock.
        ///
        /// ```compile_fail,E0004
        /// use oce_api::AssertLevel;
        /// fn inspect(value: AssertLevel) {
        ///     match value {
        #[doc = concat!($("        AssertLevel::", stringify!($level), " => (),\n",)+)]
        ///     }
        /// }
        /// ```
        ///
        /// ```
        /// use oce_api::AssertLevel;
        /// fn inspect(value: AssertLevel) {
        ///     match value {
        #[doc = concat!($("        AssertLevel::", stringify!($level), " => (),\n",)+)]
        ///         _ => (),
        ///     }
        /// }
        /// ```
        #[non_exhaustive]
        #[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
        pub enum AssertLevel {
            $($(#[$attr])* $level,)+
        }

        impl AssertLevel {
            /// Stable byte used for this level in canonical replay encodings.
            #[must_use]
            pub const fn canonical_tag(self) -> u8 {
                match self { $(Self::$level => $tag,)+ }
            }

            /// Decode a canonical replay tag. Unrecognized bytes return `None`.
            #[must_use]
            pub const fn from_canonical_tag(tag: u8) -> Option<Self> {
                match tag { $($tag => Some(Self::$level),)+ _ => None }
            }

            /// Stable lowercase spelling used in text recordings.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$level => $text,)+ }
            }

            /// Recognize only exact canonical spellings from text recordings.
            #[must_use]
            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$level),)+ _ => None }
            }

            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$level,)+];
        }
    };
}

assert_level_encodings! {
    /// Advisory warning; the transition completes.
    #[default]
    Warning => (0, "warning"),
}

#[test]
fn every_assert_level_round_trips_with_a_distinct_tag_and_spelling() {
    use std::collections::BTreeSet;

    let mut tags = BTreeSet::new();
    let mut spellings = BTreeSet::new();
    for &level in AssertLevel::ALL {
        assert!(tags.insert(level.canonical_tag()));
        assert!(spellings.insert(level.as_str()));
        assert_eq!(
            AssertLevel::from_canonical_tag(level.canonical_tag()),
            Some(level)
        );
        assert_eq!(AssertLevel::parse(level.as_str()), Some(level));
    }
    assert_eq!(AssertLevel::parse("Warning"), None);
}

#[derive(Default)]
pub(crate) struct AssertCollector {
    pub(crate) events: RefCell<Vec<AssertEvent>>,
}

impl Diagnostics for AssertCollector {
    fn warn(
        &self,
        source: &str,
        block_index: u32,
        code: oce_blocks::RuntimeWarningCode,
        message: &str,
        t: f64,
    ) {
        #[cfg(test)]
        interrupt_warning_delivery();
        self.events.borrow_mut().push(AssertEvent {
            block_index,
            code,
            block: source.to_string(),
            message: message.to_string(),
            t,
            level: AssertLevel::Warning,
        });
    }
}

// Exercise an unwind inside either real facade sink, after the swap in checked mode.
#[cfg(test)]
std::thread_local! {
    pub(crate) static INTERRUPT_DELIVERY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) fn interrupt_warning_delivery() {
    if INTERRUPT_DELIVERY.replace(false) {
        panic!("interrupted facade warning delivery");
    }
}

impl Engine {
    /// Inspect the latest output value by connector path or declared boundary-output alias.
    ///
    /// This is a latest-state, non-receipt view. Load, restore and parameter resume can replace
    /// the observed state without executing a frame. Use [`crate::CompletedFrame`] for immutable,
    /// correlated boundary outputs and warnings from an accepted transition. Internal connector
    /// observations do not enlarge that receipt's executable boundary output set.
    ///
    /// Values retain native types, declared units and exact Real bits.
    ///
    /// # Errors
    /// Returns [`crate::EngineStateError::FrameTainted`] inside [`OcError::State`] after an
    /// interrupted frame, before looking up `point`. Otherwise an unknown output returns
    /// [`OcError::UnknownPoint`]. Does not panic.
    pub fn get_output(&self, point: &str) -> Result<Value, OcError> {
        self.ensure_frame_untainted()?;
        let id = self
            .io
            .resolve_output(point)
            .ok_or_else(|| OcError::UnknownPoint {
                path: point.to_owned(),
            })?;
        Ok(self.state.values[id.0 as usize].clone())
    }
}
