---
section: Migration notes
---
- `EngineStateSnapshot::from_bytes` proves less than it did: bytes with a wrong value count, a wrong
  type or an ordinal outside its class decode, and only `restore_state` refuses them. If you screen
  stored snapshots with `from_bytes` alone, also restore them, or first compare the snapshot's
  `program_identity()` with the `identity()` of the engine's `program_manifest` (#1261).
