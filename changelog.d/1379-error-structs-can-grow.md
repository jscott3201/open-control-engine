---
section: Changed
---
- **Breaking (API):** `oce-semantics`, `oce-author`, `oce-bind`, `oce-replay`: `IoError`,
  `RecordError`, `IoFault`, `RecordFault`, `oce_bind::Error` and `NumericRefusal` are
  `#[non_exhaustive]`: their fields can be read, but no other crate can write one out (#1379).
