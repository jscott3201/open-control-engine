---
section: Changed
---
- **CLI:** `oce check` prints `min` `1e-5` for `delta` of `MovingAverage` and `1e-37` for `period` of
  `SampleTrigger`, where it was 0. `Engine::params` gives the same. `oce catalog` shows the new limits,
  also the one of a `Td` of `Ramp` that is left out (#1346).
