---
section: Added
---
- `ReplacedValue`: the value entered and the one used, from `Diagnostic::replaced()` and
  `DiagnosticRecord::replaced()`. The warning on a `VariablePulse` with a `period` below
  `2 * minTruFalHol` has both. `oce_blocks::used_parameter_values` gives the used one and what it
  comes from (#1343, #1453).
