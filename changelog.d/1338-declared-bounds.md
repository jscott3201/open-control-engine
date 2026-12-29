---
section: Changed
---
- **CLI:** `oce check` prints the enforced limits of a `LimitSlewRate` as `min` and `max`: `1e-37` for
  `raisingSlewRate`, `-1e-37` for `fallingSlewRate`, `1e-15` for `Td`. `Engine::params` gives the same.
  `oce catalog` still shows only the class rules (#1338).
