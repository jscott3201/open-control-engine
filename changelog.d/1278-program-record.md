---
section: Changed
---
- A load and a resume with edits now build the execution manifest that each checkpoint built before.
  For the 213-block controller a checkpoint takes 3 µs, not 0.7 ms, but an edited resume takes 1 ms,
  not 0.02 ms, and a loaded engine keeps 2 KB more (#1278).
