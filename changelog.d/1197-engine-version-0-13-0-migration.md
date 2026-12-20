---
section: Migration notes
---
- Recompile blobs from source, start fresh state, recapture replay records and rerun verification
  on 0.13.0 (#1197). The execution profile keeps the label `HostTick-v1`, so a 0.12.0 descriptor
  or replay record fails `check_compatible` with `Build`. Match `ExecutionProfile`, not
  `MalformedDescriptor`, for a replay record that carries a label other than `HostTick-v1`.
