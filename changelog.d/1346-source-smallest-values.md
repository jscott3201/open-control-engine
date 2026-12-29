---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse `delta` of `MovingAverage` below `1e-5` s, which ran
  as `1e-5`, `period` of `SampleTrigger` below `1e-37` s, and `Ramp` without `Td` where a thousandth of
  `raisingSlewRate` is below `1e-15`, at a load and at a parameter change (#1346).
