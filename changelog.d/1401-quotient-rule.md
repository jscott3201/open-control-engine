---
section: Changed
---
- **Breaking (API):** `CatalogRule` of `oce-api` has a new case, `RealQuotientGreaterOrEqual`: a limit on
  the quotient of two parameters in some modes of a block. Only `parameter_limits()` has it. The catalog
  JSON, its schema and its tag did not change (#1401).
