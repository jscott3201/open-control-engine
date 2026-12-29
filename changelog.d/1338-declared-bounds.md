---
section: Changed
---
- `Engine::params` gives the enforced limits of a `LimitSlewRate` as `min` and `max` in `ParamAttrs`:
  `1e-37` for `raisingSlewRate`, `-1e-37` for `fallingSlewRate` and `1e-15` for `Td`. `oce catalog`
  still shows only the rules of the class (#1338).
