---
section: Changed
---
- **Breaking (API):** `oce-graph`: `BlobSource` has a new field, `frame_period`. `encode` refuses a
  source with a stateful block whose state length differs from the one its parameters and that
  period give (`EncodeFault::StateLengthMismatch`) (#1313).
