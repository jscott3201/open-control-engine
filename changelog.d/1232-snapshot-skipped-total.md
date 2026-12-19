---
section: Changed
---
- **Breaking (format):** every engine state snapshot now ends with the frame driver's skipped
  total, eight bytes after the state words. It is always `+0.0` in this release: a restore refuses
  any other finite total with `InvalidBlockState` and the decoder a non-finite one (#1232).
