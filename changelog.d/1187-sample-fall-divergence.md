---
section: Changed
---
- A known difference is registered (`DVG-000018`): behind `Not(SampleTrigger)` a counter, sampler or
  reset fires at each instant in OpenModelica 1.27.1, as in the specification, and not in the
  engine, which gives what it gave before (#1187).
