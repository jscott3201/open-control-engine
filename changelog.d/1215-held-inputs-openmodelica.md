---
section: Added
---
- The six classes that hold their inputs between frames, the PID classes aside, are checked against
  OpenModelica 1.27.1 at every frame of a pilot each. The difference shrinks with the solver's
  tolerance, to below 1e-10 at 1e-12 (#1215).
