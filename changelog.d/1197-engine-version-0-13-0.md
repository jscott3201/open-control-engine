---
section: Changed
---
- **Breaking (format):** The engine version is 0.13.0. Blobs and state snapshots written by 0.12.0
  are refused with `EngineVersionMismatch` although their layouts are unchanged, and verification
  receipt IDs move with the version (#1197).
