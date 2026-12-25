---
section: Changed
---
- **Breaking (API):** `oce-api`: `PID` and `PIDWithReset` respond exactly to the error of the frame
  before, held over the interval, the derivative filter and the anti-windup term included. Before,
  the integral took one explicit step with the frame's own error, so outputs change (#1214).
