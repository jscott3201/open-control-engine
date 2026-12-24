---
section: Migration notes
---
- A pulse one frame wide into `TimerAccumulating.u`, for example from `Change` or `Edge`, now adds
  one frame period to `y`; 0.13.0 counted none of it. `passed` can become true from pulses alone.
  Check every timer that a pulse feeds, and its threshold (#1212).
