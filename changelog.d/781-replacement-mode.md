---
section: Changed
---
- **CLI:** Unix replacements copy only ordinary read/write/execute permissions. `oce fmt
  --write` leaves canonical files alone. If special bits are required, explicitly restore
  them after reviewing the new file (#781).
