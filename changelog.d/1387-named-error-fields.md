---
section: Changed
---
- **Breaking (API):** `oce-api`, `oce-cxf`, `oce-expr`, `oce-graph`, `oce-semantics`, `oce-store`,
  `oce-author`, `oce-replay`: every field of an error case has a name, such as `path` or `source`.
  This changes no message, code or cause (#1387).
