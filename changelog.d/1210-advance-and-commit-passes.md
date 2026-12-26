---
section: Added
---
- **Breaking (API):** `oce-blocks`: `Block` gains `advance_state` and `commit_state`, no-ops by
  default. Code that runs a block itself calls the first before emit, the second after update. A block
  that overrides neither is unchanged. `NumericPass` in `oce-graph` gains `Advance` and `Commit`
  (#1210).
