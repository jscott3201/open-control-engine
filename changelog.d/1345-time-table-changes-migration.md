---
section: Migration notes
---
- When you change several cells of a `TimeTable`, `period` or `timeScale`, make all of the changes in
  one call of `Engine::set_params`, as the
  [guide](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#several-changes-in-one-call)
  says. With single calls of `set_param`, a change can be refused on the way to a table that a load
  accepts (#1345).
