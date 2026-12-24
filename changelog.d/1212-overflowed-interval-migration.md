---
section: Migration notes
---
- Checked execution refuses every later frame after an input so large that its integral overflows.
  Submit a frame at the last accepted time with a corrected input. That works only if the held value
  comes from host inputs alone. Otherwise reset the integrator, or load again and restore a snapshot
  from before the large value was held, or start fresh (#1212).
