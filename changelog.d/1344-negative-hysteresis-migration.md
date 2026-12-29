---
section: Migration notes
---
- A file with a negative `h` on `Greater`, `GreaterThreshold`, `Less` or `LessThreshold` loaded before
  and is refused now. Write `h = 0` to keep the behaviour that it had, or the width of the band that
  you meant, as a positive number. Check the values that a site enters too. `oce check` prints the limit
  as `min` (#1344).
