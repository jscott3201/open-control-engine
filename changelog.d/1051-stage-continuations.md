---
section: Fixed
---
- **Breaking (API):** `oce-api` snapshot and checkpoint capture and restore and
  `oce-graph` word imports now refuse genuine `Stage` latches where a positive
  hold rounds away at either deadline sign. Scheduled capture aborts `oce-replay`
  even under `RecordAndContinue` (#1051).
