---
section: Migration notes
---
- In reference execution, one NaN `u` into `LimitSlewRate` now needs a restored snapshot or a new run
  to clear; `Ramp` clears when `active` next rises. Keep checked execution, which refuses the frame
  and leaves the state unchanged, or replace a NaN before the frame (#1213).
