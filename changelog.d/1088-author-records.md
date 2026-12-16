---
section: Changed
---
- **Breaking (API):** `oce-author` replaces `SemanticPoint` with a connector unit,
  ordered records and imported identities. `to_wire_string` now returns a `Result`.
  Default emission keeps imported namespaces; `Sequence::rebase` requires payload
  acknowledgement (#1088).
