---
section: Added
---
- `oce-blocks`: `RegistryEntry::build` takes an optional declared `FramePeriod`. A `MovingAverage`
  built with one keeps only the history that such frames need, so its state is smaller (#1312).
