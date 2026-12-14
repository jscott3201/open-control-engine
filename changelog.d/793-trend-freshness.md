---
section: Added
---
- `oce-verify` accepts an optional `maxGap` in seconds per unsampled commissioning
  reference. A log stays fresh through expiry. Unmasked staleness prevents a pass
  without hiding measured failures. Receipts include the limit, bounded interval
  evidence and full totals only when enabled (#793).
