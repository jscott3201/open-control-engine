---
section: Migration notes
---
- A file with a `PID` or `PIDWithReset` in PD or PID mode that loaded can be refused now; `oce check`
  prints `not-loadable`. Look for `Nd` above about `Td * 1e13`, and for `Td` below `1e-12` without `Nd`.
  Raise `Td`, lower `Nd`, or choose P or PI if no derivative is wanted. On a stopped
  `PIDWithReset`, PID to PI is the only one of these changes of mode that needs no reload. Check a site's values too (#1401).
