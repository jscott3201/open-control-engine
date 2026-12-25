---
section: Migration notes
---
- Delete match arms for `NumericExpression::FallingStep`, `FilterIncrement` and `RisingStep`, and
  rules on the receipt labels `falling-step`, `filter-increment` and `rising-step`. A slew step that
  meets a non-finite value now faults at a block input, output or state word. Do not index
  `NumericExpression::ALL` by ID: the IDs have gaps (#1213).
