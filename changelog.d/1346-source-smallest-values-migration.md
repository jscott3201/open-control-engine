---
section: Migration notes
---
- A file with a value below one of three limits loaded before and is refused now; `oce check` prints
  `not-loadable`. For the same output write `delta = 1e-5` in a `MovingAverage` with less, and
  `Td = 1e-15` in a `Ramp` with a `raisingSlewRate` below `1e-12` and no `Td`. Give a `SampleTrigger`
  below `1e-37` s the period that you mean. An `h` of `Stage` one rounding step outside `0.001/n` or
  `0.5/n` is refused too: write the limit, which loads for every `n`. Check a site's values too (#1346).
