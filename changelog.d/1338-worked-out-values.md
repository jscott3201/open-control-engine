---
section: Fixed
---
- **Breaking (API):** `oce-api` refuses a parameter left out whose worked-out value is infinite, with
  `non-finite-parameter`, in every class. An example is `Td` of a `LimitSlewRate` with a
  `raisingSlewRate` of `1e308` (#1338).
