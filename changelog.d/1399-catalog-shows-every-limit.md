---
section: Changed
---
- **CLI:** `oce catalog` also shows the limits that a load enforces beside the catalog's rules, such
  as `h >= 0.0` of `CDL.Reals.Greater`. Each of these lines ends in `(not part of the catalog tag)`,
  in text and in `range` of `--json`. No other line changed (#1399).
