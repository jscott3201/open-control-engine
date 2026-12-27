---
section: Changed
---
- **Breaking (API):** `oce-api`, `oce-blocks`, `oce-cxf`, `oce-expr`, `oce-graph`, `oce-semantics`,
  `oce-author`, `oce-bind`, `oce-diff`, `oce-registry`, `oce-replay`, `oce-verify`, `oce-vocab`: each
  error enum and each case with fields is `#[non_exhaustive]`, so later versions can add to it (#1379).
