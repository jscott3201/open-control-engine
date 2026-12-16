---
section: Migration notes
---
- Reload CXF with one quantity declaration per connector. Replace orphan, false or
  unsupported delta markers with the intended native `S231:quantity`; never infer
  pressure differences from Pa. Recheck IDs, bindings, CLI expectations and temperature
  mappings, rebuild affected blobs and take fresh snapshots. Keep the source for
  upstream readers that ignore native quantity text (#1116).
