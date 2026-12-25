---
section: Added
---
- `Engine::state_snapshot_len` gives a snapshot's length before a capture; it changes only with a
  load or an edited resume. `EngineCheckpoint::write_snapshot` writes the bytes into the host's
  buffer without allocating (#1261).
