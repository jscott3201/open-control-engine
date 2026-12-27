---
section: Added
---
- In `oce-semantics`, `IoError::new` and `RecordError::new` build these errors. In `oce-graph`, a
  `FrameRefusal` converts into a `CheckedFrameError`. They serve code that wrote the values out
  before (#1379).
