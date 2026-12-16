---
section: Changed
---
- **Breaking (API):** `oce-cxf` checks `urn:oce:io` and refuses exports losing
  captured endpoints. `oce-api`, `oce-model`, `oce-semantics` and `oce-store`
  distinguish connector keys, frame inputs, receipts and opt-in declarations
  with exact domains and subject-local settings (#1087).
