---
section: Changed
---
- **Breaking (format):** Engine 0.12.0 rejects older blobs and snapshots with
  `EngineVersionMismatch`. Effective labels and bounds can change points, exports, state
  manifests and boundary content IDs. Revisions stay at 1 and IDs retain `oce:canon1:`
  (#829).
