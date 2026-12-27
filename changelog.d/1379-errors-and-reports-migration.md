---
section: Migration notes
---
- In a `match` over an error, end the fields in `..` and add a last arm: `OcError::UnknownPoint(path)`
  becomes `OcError::UnknownPoint { 0: path, .. }`. Only `oce_store::StoreError` and
  `oce_replay::SourceError`, which a host's own code returns, can still be written out with fields: a
  test takes any other error from an engine that refuses. Read each report, or ignore it on purpose:
  `let _ = engine.resume()?;`
  ([guide](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#reports-and-errors))
  (#1379).
