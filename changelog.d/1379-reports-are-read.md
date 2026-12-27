---
section: Changed
---
- **Breaking (API):** `oce-api`, `oce-cxf`, `oce-semantics`, `oce-author`, `oce-bind`, `oce-verify`:
  the compiler warns when a host drops a report that can hold warnings, such as that of `load_cxf` or
  `resume`. A build that denies warnings then fails (#1379).
