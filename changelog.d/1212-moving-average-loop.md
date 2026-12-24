---
section: Changed
---
- **Breaking (API):** `oce-api`: a feedback loop through `MovingAverage` and no integrator is refused
  with `continuous-loop` instead of `algebraic-loop`. A loop that a `CDL.Discrete` block cuts still
  loads (#1212).
