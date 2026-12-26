---
section: Changed
---
- `Engine::set_param` takes time in proportion to the size of a table, not to its square: about
  2 ms instead of 61 ms for one cell of a `TimeTable` with 5,000 rows (#1354).
