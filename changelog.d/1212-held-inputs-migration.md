---
section: Migration notes
---
- Revalidate expected outputs of a model with `IntegratorWithReset`, `MovingAverage` or
  `TimerAccumulating`. An average shows an input one frame later. An integral now counts the input of
  the first frame and of a reset frame, so at a constant frame period it runs one frame of input
  ahead of 0.13.0. A timer counts the last interval of each true run. Handle `continuous-loop` for a
  loop through `MovingAverage` (#1212).
