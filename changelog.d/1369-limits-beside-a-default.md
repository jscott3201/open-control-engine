---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` refuse a `PID` or `PIDWithReset` with `yMin` above
  `yMax` also where one is left out. `yMin = 5` alone loaded and ran above `yMax = 1`, its default.
  At a limit equal to that default, `oce-api` warns and `oce-author` refuses (#1369).
