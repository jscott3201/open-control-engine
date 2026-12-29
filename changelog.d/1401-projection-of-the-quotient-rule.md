---
section: Changed
---
- **Breaking (API):** `ParamRuleProjection` of `oce-blocks` has a new required method,
  `real_quotient_greater_or_equal`, for the limit on the quotient of two parameters. An implementation
  outside this repository does not compile without it (#1401).
