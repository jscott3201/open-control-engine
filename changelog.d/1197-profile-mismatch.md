---
section: Changed
---
- **Breaking (API):** `oce-api`: `CompatibilityDescriptor::execution_profile` returns
  `EventSettled-v1`. A 0.12.0 descriptor or replay record now fails `check_compatible` with
  `ExecutionProfile` rather than `Build` (#1197).
