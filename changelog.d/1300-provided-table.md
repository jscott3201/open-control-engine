---
section: Changed
---
- **Breaking (format):** An `oce/bind/v1` request has one more host table, `provided`, for an
  input that the host computes and no building point supplies. The table is required and can be
  empty. A request without it is refused as `malformed` (#1300).
