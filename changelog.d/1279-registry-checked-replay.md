---
section: Changed
---
- **Breaking (API):** `oce-registry` and `oce fetch` refuse a rule that only Checked execution
  refuses (cause `checked-refused`) and a bundle whose receipt records no Checked run (cause
  `no-checked-run`), and say what to do: `VerificationError::explanation` (#1279).
