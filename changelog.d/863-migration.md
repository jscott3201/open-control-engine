---
section: Migration notes
---
- For CXF (#863), replace identity aliases with absolute IRIs or prefixed names. Use bare
  strings for literal unit or quantity text. Remove `@` entries from context maps, rename
  edge-colon terms and keep one instance type. Use S231 primitive names and full
  `http://www.w3.org/2001/XMLSchema#` IRIs: `string` for terms, `double`, `float`, `decimal`,
  `integer`, `int` or `long` for bounds. Rerun `oce check`, regenerate content IDs and rebuild
  blobs for changed quantities.
