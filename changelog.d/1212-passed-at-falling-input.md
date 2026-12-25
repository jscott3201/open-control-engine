---
section: Fixed
---
- `TimerAccumulating.passed` becomes true at the frame where `u` falls if the accumulated time
  crossed `t` before that frame. It stays false when the two coincide, as the source documents
  (#1212).
