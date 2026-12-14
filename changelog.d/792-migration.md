---
section: Migration notes
---
- Remove `SamplingRequired` matches and update CLI code lists. For unsampled
  `aligned-grid` references supply the named files and handle a receipt and exit
  0 or 1 instead of expecting exit 2. Keep an explicit `sampling` for grid-point
  comparison. Read step bounds at repeated times in left, exact, right order (#792).
