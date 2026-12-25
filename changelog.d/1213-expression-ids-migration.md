---
section: Migration notes
---
- Delete match arms for `NumericExpression::FallingStep`, `FilterIncrement` and `RisingStep`, and
  rules on their receipt labels. No receipt of `Derivative`, `LimitSlewRate` or `Ramp` carries
  `filter-numerator`, `filter-step-ratio`, `filtered-value` or `weighted-filter-input` now: match the
  faulting input, output or state word instead. Do not index `NumericExpression::ALL` by ID: the IDs
  have gaps (#1213).
