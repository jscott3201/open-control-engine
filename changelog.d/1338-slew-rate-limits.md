---
section: Fixed
---
- **Breaking (API):** `oce-api` refuses a `LimitSlewRate` whose `raisingSlewRate` is below `1e-37`,
  `fallingSlewRate` above `-1e-37` or `Td` below `1e-15` s, at load and in `set_param`, as it does
  for `Ramp`. Before, a rate of 0 or of the wrong sign loaded and the output stood still (#1338).
