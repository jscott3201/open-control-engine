---
section: Fixed
---
- **Breaking (API):** `oce-cxf` and `oce-api` now refuse loads that lost
  a nested §7.10 disagreement or endpoint budget failure. A tight
  expression budget can no longer hide a disagreement on an erased port or
  silently discard an endpoint budget refusal (#1044).
