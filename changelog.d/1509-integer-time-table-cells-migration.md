---
section: Migration notes
---
- A file with an Integer `TimeTable` that has an output cell above 9007199254740992 (2^53) in magnitude
  loaded before and is refused now with `parameter-out-of-range`. Give the cell the value that you meant,
  inside that limit. A cell below 2^63 in magnitude ran as written, and one far above it gave 0. Check the
  values that a site enters too. `oce check` names each cell (#1509).
