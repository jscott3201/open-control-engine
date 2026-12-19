---
section: Migration notes
---
- Code that builds `oce_graph::EvalContext` adds `step: oce_graph::frame::frame_step(prev, t)`,
  with `prev` the previous evaluated time (`None` before the first), and `skipped: 0.0`; code
  that builds `FrameDriver` adds `skipped: 0.0` (#1230). No class stores a previous time to
  check a supplied `initial` or `step` against, so a wrong one is not detected. `Engine` and
  `blob::Executable` callers change nothing.
