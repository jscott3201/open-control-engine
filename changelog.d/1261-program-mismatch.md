---
section: Changed
---
- **Breaking (API):** In `oce-api`, `restore_state` and `restore_checkpoint` refuse the state of
  another program with `EngineStateError::ProgramMismatch`, which has both identities and model ids.
  Until now the error named the first difference (#1261).
