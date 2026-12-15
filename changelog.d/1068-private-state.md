---
section: Changed
---
- **Breaking (API):** `oce-api` removes `Engine::state_words()`. Use frame
  receipts for accepted outputs and host-approved, compatible checkpoints or
  snapshots for continuation. No host API replaces offset or partial-write
  inspection. Embedded word APIs remain available (#1068).
