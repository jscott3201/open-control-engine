---
section: Migration notes
---
- A file with a `PID` or `PIDWithReset` in PD or PID mode that loaded can be refused now; `oce check`
  prints `not-loadable`. Look for `Nd` above about `Td * 1e13`, and for `Td` below `1e-12` without `Nd`.
  Raise `Td`, lower `Nd`, or choose P or PI if no derivative is wanted. Check a site's values too. A `match`
  over every `CatalogRule` needs an arm for `RealQuotientGreaterOrEqual`, and a reader of `range` must
  accept the new line (#1401).
