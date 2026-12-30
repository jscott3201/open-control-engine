---
section: Added
---
- `oce_validate::validate_changed_parameters` checks one block, and its error says which parameters it
  was read from (`RefusedParameters::reads`). An error about the kind of one array element was read from
  that element alone, not from the whole array and its length (#1370, #1458).
