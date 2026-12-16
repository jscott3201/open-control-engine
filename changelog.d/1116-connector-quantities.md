---
section: Changed
---
- **Breaking (API):** `oce-cxf` and `oce-api` preserve connector `S231:hasQuantityKind`
  literal text and normalize only QUDT slash Pressure marked true to `PressureDifference`.
  Malformed, unsupported or conflicting claims can now prevent loading (#1116).
