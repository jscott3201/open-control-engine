---
section: Fixed
---
- **Breaking (API):** `oce-author` preserves an oversized Integer on a Real boundary
  during CXF import so validation reports `invalid-bound` instead of accepting a rounded
  Real (#719).
