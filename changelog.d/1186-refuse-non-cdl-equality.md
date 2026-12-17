---
section: Changed
---
- **Breaking (API):** `oce-expr`, `oce-cxf` and `oce-api` refuse `==` and `<>` on a Boolean,
  String or Real operand: `grounding-failed` in a parameter binding,
  `conditional-guard-unsupported` in a guard, `ExprError::UnsupportedEquality` in `oce-expr`.
  Integer and enumeration equality stay (#1186).
