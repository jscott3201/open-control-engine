---
section: Fixed
---
- `CDL.Logical.VariablePulse` rounds each cycle start to six decimals as `VariablePulse.mo` does:
  at a period of 1/3 s from time 0, a frame on 2/3 s is false. A frame within `1e-9 * period`
  plus four clock units before a moved start still counts as on it, as at any edge (#1179).
