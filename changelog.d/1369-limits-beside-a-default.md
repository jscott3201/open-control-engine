---
section: Fixed
---
- **Breaking (API):** `oce-api` refuses a `PID` or `PIDWithReset` with `yMin` above `yMax` also where one
  is left out, at a load and at a parameter change. `yMin = 5` alone loaded and ran above `yMax = 1`,
  its default. One equal to that default gives the warning on equal limits (#1369).
