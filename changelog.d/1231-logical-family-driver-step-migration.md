---
section: Migration notes
---
- Recompile blobs and discard snapshots of models that hold `Logical.Timer`,
  `TimerAccumulating`, `TrueDelay`, `TrueFalseHold`, `TrueHoldWithReset`, `VariablePulse`,
  `Proof` or `Integers.Stage` (#1231): a development blob gets `ClassSignatureMismatch`, a
  development snapshot `MalformedSnapshot`. In stored fault receipts, `Proof`'s
  delay timers move from words 0, 4, 8, 12 to 0, 3, 6, 9 and its timer entry from 16 to 12.
