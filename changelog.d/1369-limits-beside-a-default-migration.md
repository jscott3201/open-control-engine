---
section: Migration notes
---
- A file with a `PID` or `PIDWithReset` that loaded can be refused now. Look for a block with only
  `yMin`, above 1, or only `yMax`, below 0, and write the other limit too. `oce check` prints
  `not-loadable` for such a file. At exactly 1 or 0 it loads with a warning, and an authored `.oce` file
  is refused. A parameter change past the default needs a file with both limits (#1369).
