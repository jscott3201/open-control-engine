---
section: Fixed
---
- The integral of `PID` and `PIDWithReset` settles behind a limit at any frame period. With frames
  longer than `2*Ti*Ni`, 0.9 s with the default tuning, it swung or grew before: the output could
  leave its limit or alternate between the two (#1132, #1214).
