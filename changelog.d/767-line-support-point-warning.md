---
section: Fixed
---
- `CDL.Reals.Line` now warns as upstream's assert does: with `limitBelow` or `limitAbove` on,
  each evaluation where `x2 > x1` is false emits `RuntimeWarningCode::LineSupportPointsNotIncreasing`
  (`line-support-points-not-increasing`), which vector sets may now expect (#767).
