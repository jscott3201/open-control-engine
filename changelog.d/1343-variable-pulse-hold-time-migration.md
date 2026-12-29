---
section: Migration notes
---
- A file with a `VariablePulse` that loaded can be refused now. Look for a block without `minTruFalHol`
  whose `period` is zero, negative or below about `1e-35` s, and give a longer one. `oce check` prints
  `not-loadable` for such a file. Check a period that a site enters too: a change to such a value is
  refused. With `minTruFalHol` given, a short period loads as before; compare `Diagnostic::replaced()`
  with what the equipment can take (#1343).
