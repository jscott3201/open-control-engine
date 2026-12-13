---
section: Changed
---
- **CLI:** If a qualified identity exceeds 512 bytes including the namespace and root
  prefix, `oce emit --namespace` and `oce check --namespace` now exit 1 with `invalid-name`.
  `oce id --namespace` exits 2 with `not-loadable` and the `invalid-name` finding (#1008).
