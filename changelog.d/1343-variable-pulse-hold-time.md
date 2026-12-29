---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse a `VariablePulse` that leaves `minTruFalHol`
  out with a `period` of zero or below, at load and at a parameter change. The hold time is then
  `0.01 * period`, below its minimum. Such a block was on almost all the time at every `u` above 0
  (#1343).
