---
section: Migration notes
---
- A `LimitSlewRate` that loaded can be refused now. Give `raisingSlewRate` above 0. Give
  `fallingSlewRate` below 0; where it was 0 or above, leave it out to keep the result. Give `Td` where
  ten times the raising rate is below `1e-15` or infinite, as with `Modelica.Constants.inf`. Values
  from the limits that the source declares (`1e-37`, `Td` `1e-15` s) up to `1e-13` now run as given, not as `1e-13`.
  `oce check` prints the limits as `min` and `max` (#1338).
