---
section: Migration notes
---
- Revalidate expected outputs of a model with `IntegratorWithReset`, `MovingAverage` or
  `TimerAccumulating`: a frame's input now shows from the next frame on. Handle `continuous-loop`
  for a loop through `MovingAverage` (#1212).
