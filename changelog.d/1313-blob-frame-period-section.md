---
section: Changed
---
- **Breaking (format):** A compiled-schedule blob records the frame period its program was compiled
  for, in an optional sixth section. `Engine::compile_blob` writes the one its engine declared
  (#1313).
