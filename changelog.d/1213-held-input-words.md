---
section: Changed
---
- **Breaking (format):** In blobs and state snapshots, the state of `Derivative` grows by two words,
  the held `u` and `T`, and that of `LimitSlewRate` and `Ramp` by one, the held `u` (#1213).
