---
section: Changed
---
- **Breaking (API):** `oce-api`, `oce-cxf`, `oce-graph`, `oce-semantics`, `oce-author`, `oce-bind`,
  `oce-diff`, `oce-verify`: the compiler warns when a host drops a report that can hold warnings or a
  refusal, as that of `load_cxf` or `inspect_blob`. A build that denies warnings then fails (#1379).
