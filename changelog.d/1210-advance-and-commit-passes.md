---
section: Added
---
- `oce_blocks::Block` gains `advance_state` and `commit_state`, no-ops by default. The evaluator runs
  them before emit and after update, and `NumericPass` gains `Advance` and `Commit`. A block that
  overrides neither is unchanged (#1210).
