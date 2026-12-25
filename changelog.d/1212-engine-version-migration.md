---
section: Migration notes
---
- Moving to 0.14.0: recompile blobs from source, start fresh state instead of restoring a 0.13.0
  snapshot, recapture replay records and rerun verification. Receipt IDs change with the engine
  version (#1212).
