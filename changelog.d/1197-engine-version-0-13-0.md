---
section: Changed
---
- **Breaking (format):** The engine version is 0.13.0. Blobs and state snapshots written by 0.12.0
  are refused with `EngineVersionMismatch`; the layouts of several classes and of every snapshot
  also changed (#1231, #1232). Verification receipt IDs move with the version (#1197).
