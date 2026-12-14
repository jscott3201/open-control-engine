---
section: Fixed
---
- **Breaking (API):** `oce-cxf`, `oce-api` and **CLI:** `oce check` enforce S231 roles
  and exact connector inference. Directed ports must match each owner's single-direction
  listing, even for disabled or unreachable owners. Only listing both ways leaves that
  owner's direction undecided (#638).
