---
section: Changed
---
- **Breaking (API):** `oce-expr`, `oce-cxf` and `oce-api` refuse `==` and `<>` between values of
  two different enumeration types in a parameter binding (`grounding-failed`), where it grounded
  to `false`. A guard was already refused; its message now names both types (#1192).
