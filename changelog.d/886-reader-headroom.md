---
section: Fixed
---
- `oce-cxf` releases written arrays in pages and allocates sibling bindings on
  demand. In one measured case with an array listed again after a scalar,
  import and `Engine::load_cxf` each peaked at 175 MB instead of 429 MB, with the same
  refusal and limits (#886).
