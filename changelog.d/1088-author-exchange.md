---
section: Changed
---
- **Breaking (format):** Wire requires `originRoot`, `originSubject`, `unit` and
  `records`. Text adds `origin_root`, `@origin` and repeatable `@record`. CXF carries
  `urn:oce:semantic-records`; author import accepts scalar `isOfDataType` without
  connector `@type` (#1088).
