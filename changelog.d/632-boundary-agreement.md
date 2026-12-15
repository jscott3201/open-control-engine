---
section: Changed
---
- **Breaking (API):** `oce-api` shares bounds and labels across root inputs, targets and
  direct outputs. Conflicting bounds refuse instead of intersecting. Output bounds can
  narrow admission; applying Integer defaults after sharing explicit bounds can widen it
  (#632).
