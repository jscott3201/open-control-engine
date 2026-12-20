---
section: Changed
---
- **Breaking (API):** `oce-api`: a replay record whose descriptor names another execution
  profile, such as `EventSettled-v1`, now decodes and fails `check_compatible` with
  `ExecutionProfile` instead of being refused as `MalformedDescriptor` (#1197).
