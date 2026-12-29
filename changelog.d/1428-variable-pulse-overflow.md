---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse a `VariablePulse` whose used period,
  `2.02 * minTruFalHol`, overflows, with `non-finite-parameter`, at a load and at a parameter change.
  Before, it loaded, in some cases without a finding, and Checked execution refused its first frame (#1428).
