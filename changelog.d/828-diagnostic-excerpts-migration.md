---
section: Migration notes
---
- In `oce-author` and CLI JSON, use CXF and wire diagnostics for display only. Keep input identifiers for lookup. Match `wrong-shape` at `@context.<term>` for invisible bindings. For `oce validate --from wire`, branch on codes rather than parsing type names from details (#828).
