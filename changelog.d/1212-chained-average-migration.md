---
section: Migration notes
---
- An average of the deviation from an average, such as `MovingAverage` of `|u - mean(u)|`, reads high
  after a start, because the first average's output of 0 stands for one whole frame. For a constant
  50 with 60 s frames and 300 s windows it reads 50 at 60 s and 10 at 300 s; 0.13.0 read 0.001 or
  less. Give a rule or sequence with that pattern a start-up wait (#1212).
