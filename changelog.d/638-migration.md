---
section: Migration notes
---
- For CXF (#638), move primitive names to `isOfDataType`, list parameters under
  `hasParameter` and match each directed connector type to its port list. Replace
  suffix-based types with exact names such as `S231:BooleanInput`. If different
  owners intentionally claim opposite directions, use a generic `S231:Connector`
  with an explicit `isOfDataType`. Wiring rules still apply. Rerun `oce check`.
