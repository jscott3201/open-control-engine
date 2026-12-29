---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-author` compare `h` of `Stage` with `0.001/n` and `0.5/n`, not
  `h*n` with 0.001 and 0.5. For some `n` the closest Real outside a limit was accepted, and for some from
  16767 on `0.001/n` itself was refused and loads now (#1346).
