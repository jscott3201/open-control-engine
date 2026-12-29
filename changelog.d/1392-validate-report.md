---
section: Changed
---
- **Breaking (API):** `oce-validate`: `validate` and the six other calls that can warn return a
  `ValidateReport` with the list in `warnings`. The compiler warns about one that is not used, as in
  `validate(&model)?;`. The findings, their order and their texts are the same (#1392).
