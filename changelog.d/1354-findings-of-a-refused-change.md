---
section: Changed
---
- **Breaking (API):** `oce-api`: `Engine::resume` returns `ResumeReport`, and `OcError::ParamRange`
  has the field `findings`: the errors that a load of the same values would report, which
  `OcError::diagnostics()` returns too (#1354).
