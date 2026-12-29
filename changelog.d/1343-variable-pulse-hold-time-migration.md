---
section: Migration notes
---
- A file with a `VariablePulse` that loaded can be refused now. Look for a block without `minTruFalHol`
  whose `period` is zero or below, and give a period above 0. `oce check` prints `not-loadable` for such
  a file. Check a period that a site enters too: a parameter change to such a value is refused. With
  `minTruFalHol` given, a short period loads as before; compare `Diagnostic::replaced()` with what the
  equipment can take (#1343).
