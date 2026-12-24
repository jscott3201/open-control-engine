---
section: Changed
---
- **Breaking (format):** The engine version is 0.14.0. Blobs and state snapshots written by 0.13.0
  are refused with `EngineVersionMismatch`, and verification receipt IDs move with the version
  (#1212).
