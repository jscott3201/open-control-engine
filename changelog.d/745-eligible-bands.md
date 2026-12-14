---
section: Fixed
---
- **Breaking (API):** `oce-verify` builds vector and commissioning bands from eligible
  observations only. Both envelopes share ranges across the window but stop at gaps.
  Synthetic zeros no longer hide deviations, a deliberate departure from OBC §12.7.2 step 8 (#745).
