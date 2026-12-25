---
section: Migration notes
---
- Revalidate expected outputs of a model with `Derivative`, `LimitSlewRate` or `Ramp`. A step of `u`
  still shows in `Derivative.y` at its frame, but in the other two only from the next frame on. With
  constant inputs the outputs at a given time no longer depend on the frame period. Recompile blobs
  and start fresh state instead of restoring an earlier 0.14.0 development snapshot (#1213).
