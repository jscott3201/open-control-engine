---
section: Changed
---
- **CLI:** For a refused parameter change, `oce verify` says in `detail` what a load would refuse.
  `OcError::ParamRange` has the same text. Before, both named a declared range for every cause.
  `code` and `cause` stay the same (#1354).
