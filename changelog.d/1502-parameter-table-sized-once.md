---
section: Changed
---
- `Engine::load_cxf` sizes its table of parameters once. A load costs up to 19.9 MB less at its peak on
  the documents measured, and the engine holds that much less after it (#1502).
