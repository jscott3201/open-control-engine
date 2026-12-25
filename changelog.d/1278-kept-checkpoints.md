---
section: Added
---
- `Engine::checkpoint_into` captures state into a checkpoint the host keeps, without allocating once
  it is large enough. `EngineCheckpoint::to_snapshot` encodes it later, on any thread (#1278).
