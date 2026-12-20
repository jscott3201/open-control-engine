---
section: Changed
---
- **Breaking (API):** `oce-api`: a replay record whose descriptor carries a well-formed profile
  label other than `HostTick-v1` decodes and fails `check_compatible` with `ExecutionProfile`;
  a label of another name was refused as `MalformedDescriptor` (#1197).
