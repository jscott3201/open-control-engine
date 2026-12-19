---
section: Added
---
- `Engine::last_frame_time` in `oce-api` reads the model time of the last frame the engine
  accepted, bit for bit. It is `None` before the first frame and after a re-seed, so a host can
  check it against its own record of the run (#1269).
