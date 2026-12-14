---
section: Changed
---
- **Breaking (API):** `oce-verify` compares unsampled `aligned-grid` commissioning
  references over whole holds, including between logged changes. Removed
  `VerifyErrorKind::SamplingRequired` (#792).
