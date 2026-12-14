---
section: Fixed
---
- **Breaking (API):** `oce-verify` builds vector and commissioning bands from eligible
  observations only. Both envelopes share ranges across the window but stop at gaps.
  This departs from OBC §12.7.2 step 8. The obsolete `MAX_MASKED_EXCEEDANCE` is removed (#745).
