---
section: Changed
---
- **Breaking (API):** `oce-graph`: `BlobSource` has a new field, `frame_period`. `encode` refuses a
  source with a stateful block that its parameters and that period would not build
  (`EncodeFault::StateLengthMismatch`) (#1313).
