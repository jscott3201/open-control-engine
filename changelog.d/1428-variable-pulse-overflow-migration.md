---
section: Migration notes
---
- A file with a `VariablePulse` that loaded can be refused now, and `oce check` prints `not-loadable`. Look
  for a `minTruFalHol` above `8.899470964664929e307`, as with `Modelica.Constants.inf`, and give the hold
  time that you want. A change to such a value is refused too. In `oce vocab` the description of
  `non-finite-parameter` differs: nothing to change unless you compare that text (#1428).
