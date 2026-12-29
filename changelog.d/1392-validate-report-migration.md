---
section: Migration notes
---
- After `validate`, `validate_block_parameters`, `unify_attributes` and `unify_and_validate` of
  `oce-validate`, take the list from the report: `validate(&model)?.warnings`. To ignore the
  warnings on purpose, write `let _ = validate(&model)?;`. An error is taken apart as before (#1392).
