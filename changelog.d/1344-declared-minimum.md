---
section: Changed
---
- **CLI:** `oce check` prints `min` 0 for the hysteresis `h` of `Greater`, `GreaterThreshold`, `Less` and
  `LessThreshold`, where it was `null`. `Engine::params` gives the same (#1344).
