---
section: Changed
---
- **Breaking (API):** in `oce-expr`, `==` or `<>` between unlike kinds (String or enumeration
  beside Integer) is `ExprError::UnsupportedEquality`, not `TypeError`. In `oce-cxf` and
  `oce-api` a connector bound that is a refused equality is `grounding-failed`, not
  `malformed-document` (#1186).
