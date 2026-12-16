---
section: Changed
---
- **Breaking (API):** `oce-model` adds `ModelGraph::signals` for active declarations.
  `oce-validate` checks whole signals including erased nested ports. Conflicts cite their
  sources; disagreeing bounds report `bound-mismatch` (#829).
