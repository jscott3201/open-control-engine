---
section: Changed
---
- **Breaking (format):** A compiled-schedule blob can record the frame period its program was
  compiled for, in an optional sixth section. A blob without one keeps its bytes. No host can
  declare a period yet, so `Engine::compile_blob` writes the same blobs as before (#1313).
