---
section: Changed
---
- **Breaking (API):** `oce-validate`: `validate` and the six other calls that can warn return a
  `ValidateReport` with the list in `warnings`, and the compiler warns when a host drops it. The
  findings, their order and their texts are the same (#1392).
