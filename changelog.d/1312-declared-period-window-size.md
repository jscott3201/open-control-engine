---
section: Added
---
- `oce-blocks`: `RegistryEntry::build` takes an optional declared `FramePeriod`. A `MovingAverage`
  built with one keeps only the history that such frames need, so its state is smaller. No host can
  declare a period yet: `oce-api` and the blob loader still build every block without one (#1312).
