---
section: Changed
---
- **Breaking (API):** `parameter_range` of `oce-vocab` takes the class path in place of a list of rules,
  and also gives the limits beside the catalog's rules, marked with `NOT_IN_CATALOG_TAG`.
  `ParameterVocab::range` holds the same lines (#1399).
