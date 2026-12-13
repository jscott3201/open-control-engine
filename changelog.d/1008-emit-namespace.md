---
section: Changed
---
- **CLI:** `oce emit --namespace` now exits 1 with `invalid-name` instead of writing
  CXF when a qualified identity exceeds 512 bytes, including the namespace and root
  prefix (#1008).
