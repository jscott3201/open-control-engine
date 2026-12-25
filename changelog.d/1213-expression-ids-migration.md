---
section: Migration notes
---
- Delete match arms for `NumericExpression::FallingStep`, `FilterIncrement` and `RisingStep`, and
  rules on their receipt labels. The labels `filter-numerator`, `filter-step-ratio`,
  `filtered-value` and `weighted-filter-input` stay, but no receipt of `Derivative`, `LimitSlewRate`
  or `Ramp` carries them now, so a rule on class and label goes silent: match the faulting input,
  output or state word instead. Do not index `NumericExpression::ALL` by ID: the IDs have gaps
  (#1213).
