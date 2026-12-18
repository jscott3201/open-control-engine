---
section: Changed
---
- **Breaking (API):** `oce-expr`, `oce-cxf` and `oce-api` refuse `==` and `<>` on a Boolean,
  String or Real operand: `grounding-failed` in a binding, `conditional-guard-unsupported` in a
  guard, `ExprError::UnsupportedEquality` in `oce-expr`. Integer and same-type enumeration
  equality stay (#1186).
