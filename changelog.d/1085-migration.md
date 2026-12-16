---
section: Migration notes
---
- Read the expanded root and port IDs instead of assuming synthetic names. Re-export
  from original CXF to recover identities absent from old exports. Set `interface: None`
  on fresh `oce-model` graph literals with `std`, or use `..Default::default()` across
  host and firmware builds. Use the literal project key on scalar root ports,
  validate ordered tuples with `oce_api::semantic::RecordBudget`, and retain edition,
  subject, direction and ordinal separately from content IDs (#1085).
