---
section: Changed
---
- **Breaking (API):** `oce-api`: `Derivative`, `LimitSlewRate` and `Ramp` respond exactly to the
  inputs of the frame before, held over the interval. Before, they took one implicit step toward the
  frame's own input, so their outputs change (#1213).
