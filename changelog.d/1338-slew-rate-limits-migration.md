---
section: Migration notes
---
- A file or parameter change that gives `LimitSlewRate` a rate of 0 or of the wrong sign is refused
  with `parameter-out-of-range`. Give `raisingSlewRate` above 0; give `fallingSlewRate` below 0 or
  leave it out. Give `Td` if ten times the raising rate is below `1e-15` or infinite. A raising rate
  or `Td` from these limits up to `1e-13` now runs as given, not as `1e-13`. Recompile programs that
  hold the class (#1338).
