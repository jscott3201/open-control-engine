---
section: Added
---
- `PID` and `PIDWithReset` are checked at every frame against OpenModelica 1.27.1 and an exact
  reference, at frame periods from 0.25 s to 900 s. The engine equals the reference to rounding, and
  OpenModelica comes within 5.2e-10 at a solver tolerance of 1e-12 (#1216).
