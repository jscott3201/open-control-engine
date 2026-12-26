---
section: Fixed
---
- Loading a model with a very wide block, such as a `CDL.Reals.Sort` or a `RealExtractSignal` of many
  thousand ports, takes time and memory in proportion to the document. The schedule grew with inputs
  times outputs before. Schedules, compiled programs and refusals are unchanged (#1222).
