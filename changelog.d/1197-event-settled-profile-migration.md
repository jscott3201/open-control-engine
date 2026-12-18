---
section: Migration notes
---
- Expect `execution-profile:EventSettled-v1` wherever a host stores or compares the compatibility
  descriptor, and match `ExecutionProfile` for a 0.12.0 descriptor or replay record (#1197).
  Recapture replay records, recompile blobs from source, start fresh state and rerun verification
  on 0.13.0. Frame results are unchanged, so traces should match.
