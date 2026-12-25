---
section: Changed
---
- **Breaking (format):** `oce/receipt/v1` records both runs: `execution_modes`, each scenario's
  `checked` and `reference_status`, and `checked_frames` in the totals. A scenario's `status` now
  includes the Checked run, and every `receipt_id` changes (#1279).
