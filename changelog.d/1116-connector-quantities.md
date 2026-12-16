---
section: Changed
---
- **Breaking (API):** `oce-cxf` and `oce-api` read connector `S231:hasQuantityKind`
  text and QUDT slash Pressure marked true as `PressureDifference`. Malformed,
  unsupported or conflicting claims can now prevent loading (#1116).
