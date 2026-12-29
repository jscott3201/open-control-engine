---
section: Added
---
- `ReplacedValue`: the value entered and the one used, from `Diagnostic::replaced()` and
  `DiagnosticRecord::replaced()`. The warning on a `VariablePulse` with a `period` below
  `2 * minTruFalHol` has both periods. `oce_blocks::used_parameter_value` gives the used one (#1343).
