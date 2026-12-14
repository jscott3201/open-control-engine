---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-graph` refuse the whole frame with
  `ModelTimeUnrepresentable` if any positive `Stage` hold rounds away, even
  on startup, idle or repeated frames. `oce-replay` records a time refusal
  before scheduled capture (#1057).
