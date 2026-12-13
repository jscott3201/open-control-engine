---
section: Fixed
---
- **Breaking (API):** `oce-cxf` and `oce-api` reject bare integer literals outside `i64`.
  Bare `-0` is Integer zero. Real connector `min`, `max` and `nominal` now reject Integers
  above 2^53 in magnitude, as Real parameters do (#719).
