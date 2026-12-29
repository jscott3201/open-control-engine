---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse a `PID` or `PIDWithReset` in PD or PID mode with
  `Td/Nd` below `1e-13` s, the smallest time that the source allows, at a load and at a parameter change.
  It ran with a derivative part larger than that of the source (#1401).
