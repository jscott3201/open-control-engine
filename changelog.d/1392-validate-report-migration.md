---
section: Migration notes
---
- After `validate`, `unify_attributes`, `unify_and_validate` and the four `validate_…_parameters` calls
  of `oce-validate`, take the list from the report: `validate(&model)?.warnings`. To ignore the
  warnings on purpose, write `let _ = validate(&model)?;`. An error is taken apart as before (#1392).
