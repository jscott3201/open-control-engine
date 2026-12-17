---
section: Fixed
---
- `CDL.Logical.VariablePulse` rounds each cycle start to six decimals as `VariablePulse.mo`
  does: with a period of 1/3 s the cycle at 2/3 s opens at 0.666667 s, a frame on 2/3 s is
  false, and a duty ratio of 1 or more is false before a start the rounding moves later (#1179).
