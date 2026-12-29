---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse a negative hysteresis `h` of `Greater`,
  `GreaterThreshold`, `Less` and `LessThreshold` with `parameter-out-of-range`, at a load and at a
  parameter change. Before, it ran as 0 without a message (#1344).
