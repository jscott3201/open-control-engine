---
section: Migration notes
---
- Discard stored snapshots. Where you match `IncompatibleExecution` or `InvalidBlockState` to notice
  another program, match `ProgramMismatch`. To learn what differs, store `Engine::program_manifest`
  once after each load and edited resume, keyed by `identity()`, and `compare` it with the target's.
  Size storage from `Engine::state_snapshot_len`, and match `BufferTooSmall` if you call
  `write_snapshot` (#1261).
