---
section: Migration notes
---
- A file with an Integer `TimeTable` that has an output cell above 9007199254740992 (2^53) in magnitude
  loaded before and is refused now with `parameter-out-of-range`. Give the cell the value that you meant,
  inside that limit. A cell up to 2^63 ran as written; a larger one gave 0. Check the values that a site
  enters too. `oce check` names each cell (#1509).
