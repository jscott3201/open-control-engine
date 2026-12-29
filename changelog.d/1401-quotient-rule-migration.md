---
section: Migration notes
---
- A `match` over every `CatalogRule` of `oce-api` needs an arm for `RealQuotientGreaterOrEqual`. An
  implementation of `oce_blocks::ParamRuleProjection` needs the method
  `real_quotient_greater_or_equal(dividend, divisor, min, mode, members)`: return your form of the rule
  with all five fields. A reader of `range` must accept a line such as
  `Td / Nd >= 1e-13 if controllerType is PD or PID` (#1401).
