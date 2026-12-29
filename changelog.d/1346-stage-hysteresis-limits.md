---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` compare `h` of `Stage` with `0.001/n` and `0.5/n`, as the
  source does, and not `h*n` with 0.001 and 0.5. For some `n` the closest Real outside a limit was
  accepted. The finding gives both limits (#1346).
