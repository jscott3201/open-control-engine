---
section: Changed
---
- `Engine::resume` after a change takes time in proportion to the size of a table, not to its square:
  about 3 ms instead of 48 ms for a `TimeTable` with 5,000 rows (#1370).
