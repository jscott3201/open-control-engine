---
section: Migration notes
---
- In the same `match`, take each field by its name: `OcError::UnknownPoint(path)` becomes
  `OcError::UnknownPoint { path, .. }`, and `OcError::Cxf(error)` becomes
  `OcError::Cxf { source, .. }`. Read `form` in `ImportError` and `ImportReport`, not `source`. One
  table has the old and the new pattern for every case, and the changes of the note on #1379 too
  ([guide](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#from-014-to-015)).
  Only the `{:?}` text of these errors changes (#1387).
