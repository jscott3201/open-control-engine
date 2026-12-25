---
section: Changed
---
- **Breaking (API):** `oce-registry` and `oce fetch` refuse a rule that only Checked execution
  refuses (`verification-failed`, cause `checked-refused`) and a bundle whose receipt records no
  Checked run (`receipt-mismatch`, cause `no-checked-run`) (#1279).
