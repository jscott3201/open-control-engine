---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse a `VariablePulse` without `minTruFalHol` whose
  `0.01 * period` is below the source's minimum of `1e-37` s: a `period` of zero or below, or below about
  `1e-35` s. At zero or below, the output was on almost all the time for `u` above 0 (#1343).
