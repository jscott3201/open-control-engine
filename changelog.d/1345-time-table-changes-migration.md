---
section: Migration notes
---
- When you change several cells of a `TimeTable`, `period` or `timeScale`, try the refused changes
  again after the others. If a full pass accepts nothing more, load the model again with the new
  values, as the
  [guide](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#what-a-parameter-change-is-checked-against)
  says. `oce verify` only retries, so it can refuse a parameter set for such a table that it
  accepted before (#1345).
