---
section: Fixed
---
- **Breaking (API):** `oce-api` refuses a `LimitSlewRate` with `raisingSlewRate` below `1e-37`,
  `fallingSlewRate` above `-1e-37` or `Td` below `1e-15` s, at load and at a parameter change. Before,
  a raising rate of 0 or below stood still and a falling rate of 0 or above ran as minus that
  (#1338).
