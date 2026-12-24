---
section: Migration notes
---
- Revalidate expected outputs of a model with `IntegratorWithReset`, `MovingAverage` or
  `TimerAccumulating`: a frame's input now shows from the next frame on (#1212). Handle
  `continuous-loop` for a loop through `MovingAverage`. If checked execution refuses every frame after
  an input so large that its integral overflows, submit a frame at the last accepted time with a new
  input.
