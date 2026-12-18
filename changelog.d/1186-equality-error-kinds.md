---
section: Changed
---
- **Breaking (API):** in `oce-expr`, `==` or `<>` between unlike kinds, but Integer beside
  Real, is `ExprError::UnsupportedEquality`, not `TypeError`. A connector bound comparing
  two Booleans, Strings, numbers (one Real) or enumeration types is `grounding-failed`, not
  `malformed-document` (#1186).
