---
section: Migration notes
---
- A model whose integrator or `MovingAverage` output returns to its own input through Real
  blocks, with no `CDL.Discrete` block on the loop, no longer loads (#1208). Insert a
  `CDL.Discrete.UnitDelay` or a sampler (`Sampler`, `ZeroOrderHold`) at the period the loop
  should be sampled at and revalidate it, since its behaviour changes, or open the loop. Code
  matching `BuildError` or `BlobError` adds a `ContinuousLoop` arm, and receipt readers the
  `continuous-loop` code.
