---
section: Fixed
---
- `oce-cxf` releases written arrays in pages and allocates sibling bindings on
  demand. A large array listed again after a scalar now peaks below 176 MB
  instead of 429 MB in both import and `Engine::load_cxf`, with the same
  refusal and limits (#886).
