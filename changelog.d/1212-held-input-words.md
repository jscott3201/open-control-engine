---
section: Changed
---
- **Breaking (format):** The state of `IntegratorWithReset` and of `MovingAverage` grows by one word,
  the held input, in blobs and state snapshots. `MovingAverage.y` no longer depends directly on `u`,
  which moves the schedule in some blobs (#1212).
