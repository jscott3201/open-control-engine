---
section: Fixed
---
- **Breaking (API):** `oce-verify` refuses an integer token above 2^53 in magnitude
  on a Real port or parameter with `value-not-representable`, even when binary64
  can represent that particular integer exactly (#719).
