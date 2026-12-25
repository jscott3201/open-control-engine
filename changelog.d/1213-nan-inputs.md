---
section: Changed
---
- **Breaking (API):** `oce-api`: in reference execution a NaN input to `LimitSlewRate` or to an active
  `Ramp` stays in the output, until `active` next rises for `Ramp`. Before, the next frame dropped it.
  Checked execution refuses the frame, as before (#1213).
