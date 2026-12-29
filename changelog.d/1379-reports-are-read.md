---
section: Changed
---
- **Breaking (API):** `oce-api`, `oce-cxf`, `oce-graph`, `oce-semantics`, `oce-author`, `oce-bind`,
  `oce-diff`, `oce-verify`: the compiler warns of unused reports that can hold warnings or a
  refusal, as in `engine.resume()?;`. Not for `drop(..)`, `.ok();`, `let _ = ..` or an unused field read
  (#1379).
