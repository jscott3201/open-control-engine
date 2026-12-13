---
section: Changed
---
- `oce-author` and `oce` now accept authored identifiers up to 128 bytes, up from 64,
  so longer Brick class names can include a qualifier. Keep each qualified identity within
  512 bytes, including the namespace and root prefix, to preserve diagnostic locations (#1008).
