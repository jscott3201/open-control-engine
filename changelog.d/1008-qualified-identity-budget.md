---
section: Changed
---
- **Breaking (API):** `oce-author` now reports `invalid-name` for authored qualified
  identities longer than 512 bytes, including the namespace and root prefix. Previously,
  only a long custom namespace combined with a root prefix could exceed this limit (#1008).
