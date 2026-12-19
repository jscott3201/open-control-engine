---
section: Migration notes
---
- Recompile blobs that hold `IntegratorWithReset`, `Derivative`, `LimitSlewRate`, `Ramp`,
  `MovingAverage`, `PID` or `PIDWithReset`, and recapture every development snapshot (#1232):
  they get `ClassSignatureMismatch` and `MalformedSnapshot`. In stored fault receipts, state words
  after the previous time move down by one. Code that calls an `oce-blocks` block itself builds
  its context with `with_initial` and `with_step`.
