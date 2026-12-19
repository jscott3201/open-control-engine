---
section: Added
---
- The benchmarks page records, for five fixtures in each execution mode, the heap a loaded engine
  keeps, the heap one `RunSeed::fresh_engine` child adds, the state snapshot's length and the
  allocations of one capture. They are byte observations, not budgets or timings (#1243).
