---
section: Migration notes
---
- A `LimitSlewRate` that loaded can be refused now. Give `raisingSlewRate` above 0, and
  `fallingSlewRate` below 0 or leave it out. Give `Td` where ten times the raising rate is below
  `1e-15` or infinite, as with `Modelica.Constants.inf`. A rate or `Td` from the source's limit (`1e-37`,
  `1e-15` s) up to `1e-13` now runs as given, not as `1e-13`. Content IDs do not move (#1338).
