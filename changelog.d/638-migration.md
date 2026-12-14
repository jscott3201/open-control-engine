---
section: Migration notes
---
- For CXF (#638), move primitive names to `isOfDataType`, list parameters under
  `hasParameter` and match each directed connector type to its port list. Replace
  suffix-based types with exact names such as `S231:BooleanInput` or supply an explicit
  datatype on a generic `S231:Connector`. Rerun `oce check`.
