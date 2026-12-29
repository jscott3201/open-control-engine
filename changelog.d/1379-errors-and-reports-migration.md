---
section: Migration notes
---
- In a `match` over an error, end the fields in `..` and add a last arm. Only
  `oce_store::StoreError` and `oce_replay::SourceError`, which a host's own code returns, can still
  be written out with fields: a test takes any other error from an engine that refuses. Read each
  report, or ignore it on purpose with `let _ = engine.resume()?;`: a build that denies warnings fails
  on an unused one
  ([guide](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#reports-and-errors))
  (#1379).
