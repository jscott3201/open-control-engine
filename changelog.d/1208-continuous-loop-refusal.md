---
section: Changed
---
- **Breaking (API):** `oce-graph` and `oce-api` refuse at load a feedback loop closed through a
  `CDL.Reals.IntegratorWithReset` or `MovingAverage` with no `CDL.Discrete` block on it, which
  loaded before: `BuildError::ContinuousLoop`, receipt code `continuous-loop` (#1208).
