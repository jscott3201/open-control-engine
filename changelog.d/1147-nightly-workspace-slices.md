---
section: Changed
---
- The nightly release gate runs each suite once. The debug workspace suite runs
  in three nextest slices, one job each with its own 15-minute budget, after a
  check that every test is in exactly one slice. `bash .agents/gate.sh full`
  runs the same slices in turn (#1147).
