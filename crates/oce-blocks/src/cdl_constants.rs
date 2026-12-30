//! Values of the source package `CDL.Constants` that parameter limits are written with.

/// `CDL.Constants.small`, `1e-37`: the smallest number that the sources declare as a limit of a
/// parameter or compare with zero.
///
/// `SampleTrigger`, `VariablePulse`, the slew rates, the source `Ramp`, the three source `Pulse`
/// blocks and the Integer and Boolean time tables read it from here, and so does the parameter check
/// of `oce-validate`. `Constants.mo` writes `1E-37`, recorded in
/// `tools/reference-catalog/Buildings.Controls.OBC.CDL.catalog.json`. The name `small` in an
/// expression has the same value (`oce_expr::BuiltinConst::Small`), which a test in `oce-cxf`, the
/// crate that depends on both, holds to this one.
pub const SMALL: f64 = 1e-37;
