---
section: Migration notes
---
- Checked execution refuses a `Derivative` frame whose `(k/T)*(u - x)` overflows. After an accepted
  `u` near the largest `f64`, the state `x` is as large, so later ordinary frames can be refused too.
  Submit frames with `k = 0` until `x` has decayed, or load the model again (#1213).
