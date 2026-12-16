---
section: Migration notes
---
- Move `semantic.unit` to `Boundary.unit` and wire `unit`. Replace old tags with reviewed
  tuples; use `records: []` if absent. For fresh wire set `originRoot` to `""` and both
  `originSubject` strings (`direction`, `iri`) to `""`. Reimport original CXF to recover
  identity. Handle wire errors, use `EmitOptions::with_namespace` for an explicit
  namespace, use `rebase` for intentional moves and renew bindings.
  Read `boundary.records[ordinal].field` in author diffs (#1088).
