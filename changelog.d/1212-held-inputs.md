---
section: Changed
---
- **Breaking (API):** `oce-api`: `IntegratorWithReset`, `MovingAverage` and `TimerAccumulating`
  hold each frame's input until the next frame and integrate it exactly. Before, a frame's input
  counted for the interval before it, so their outputs change (#1212).
