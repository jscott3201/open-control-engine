---
section: Added
---
- `restore_state` and `restore_checkpoint` refuse the state of an engine with another declared frame
  period, or with one on a single side, with `EngineStateError::FramePeriodMismatch`. This holds for
  every program, with a moving window or without (#1314).
