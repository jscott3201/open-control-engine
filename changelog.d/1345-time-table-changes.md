---
section: Fixed
---
- **Breaking (API):** `oce-api`: `Engine::set_param` refuses a change that leaves a `TimeTable` a
  load would refuse: times that fall, a last time at or past `period`, a first time that is not 0,
  or a periodic Real table without a span. Before, the engine ran on such a table (#1345).
