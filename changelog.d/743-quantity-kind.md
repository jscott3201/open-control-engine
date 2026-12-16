---
section: Changed
---
- **Breaking (API):** `oce-cxf` reads connector `qudt:hasQuantityKind` IRI nodes,
  preserving the supplied IRI. Dual quantity keys refuse. `oce-verify` can reject a
  temperature conversion that conflicts with the imported kind (#743).
