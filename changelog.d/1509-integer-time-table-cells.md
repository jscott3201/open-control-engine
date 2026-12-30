---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse an output cell of `CDL.Integers.Sources.TimeTable`
  above 2^53 in magnitude, at a load and at a parameter change. Before, a cell such as `1e300` gave the
  output 0 without a message, and one of 2^63 was one too small (#1509).
