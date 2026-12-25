---
section: Changed
---
- **CLI:** `oce bind` reports a new decision, `provided`, with the reason `host-declared` and the
  selection `{"provided": id}`. Such a row rests on the host's declaration, not on a point. It
  counts as resolved for `eligible` and is no `binding-refused` finding (#1300).
