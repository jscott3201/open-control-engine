---
section: Fixed
---
- **Breaking (API):** `oce-api`: `Greater`, `GreaterThreshold`, `Less` and `LessThreshold` with a
  hysteresis `h` below `1e-10` compare without memory, as their sources do. Before, every positive `h`
  had a dead band. `1e-10` keeps its own, and the notes in `oce catalog` say so (#1429).
