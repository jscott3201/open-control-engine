---
section: Changed
---
- **Breaking (API):** `oce-author`: the field `source` of `ImportError` and `ImportReport`, the form
  of the document, is now `form`. In every other error, `source` is the error that a case wraps. The
  messages and the report of `oce import` stay the same (#1387).
