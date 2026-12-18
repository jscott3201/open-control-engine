---
section: Changed
---
- **Breaking (API):** `oce-graph`'s blob decoder refuses a blob holding such a loop with
  `BlobError::ContinuousLoop`, naming the block, and `oce_api::inspect_blob` reports it as the
  summary's `decode_refusal` (#1208).
