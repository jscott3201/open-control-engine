---
section: Migration notes
---
- A file with a `VariablePulse` that loaded can be refused now, and `oce check` prints `not-loadable`. Look
  for a `minTruFalHol` above `8.899470964664929e307`, as with `Modelica.Constants.inf`, and give the hold
  time that you want. A change to such a value is refused too (#1428).
