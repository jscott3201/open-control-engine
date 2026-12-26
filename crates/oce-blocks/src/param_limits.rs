//! Limits that the parameter check applies beside a class's own rules (issue #1354).
//!
//! A class's [`ParamRule`] list is part of its signature, and so of every content id and of the
//! catalog tag. A limit that only refuses more values changes no result a valid model computes, so
//! it goes into the table here instead: a row moves no content id, no class signature and no
//! catalog tag.
//!
//! The parameter check of `oce-validate` is the one reader, at a load and after a parameter
//! change alike. Nothing that builds or runs a block reads the table, and neither does the
//! compiled-schedule blob decoder: like the class rules, a limit is the load gate's to enforce.

use crate::ParamRule;

/// What the parameter check applies to one class beside its own rules.
///
/// ```compile_fail,E0639
/// use oce_blocks::ParamLimits;
/// fn rebuild(row: ParamLimits) { let _ = ParamLimits { ..row }; }
/// ```
///
/// ```
/// use oce_blocks::ParamLimits;
/// fn inspect(row: ParamLimits) { let ParamLimits { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct ParamLimits {
    /// The class, by its canonical path.
    pub class_path: &'static str,
    /// Further rules, judged like the class's own.
    pub rules: &'static [ParamRule],
    /// The parameters that are judged where a model leaves them out: by the class's rules and by
    /// [`Self::rules`], on the value that the block works out
    /// ([`crate::derived_parameter_value`]). A rule says nothing about any other parameter that
    /// is left out.
    pub judged_when_left_out: &'static [&'static str],
}

impl ParamLimits {
    /// The row of `class_path`.
    #[must_use]
    pub const fn new(
        class_path: &'static str,
        rules: &'static [ParamRule],
        judged_when_left_out: &'static [&'static str],
    ) -> Self {
        Self {
            class_path,
            rules,
            judged_when_left_out,
        }
    }
}

/// The limits in force, at most one row for each class. No class has one yet.
pub const PARAM_LIMITS: &[ParamLimits] = &[];

#[cfg(test)]
#[path = "param_limits_tests.rs"]
mod tests;
