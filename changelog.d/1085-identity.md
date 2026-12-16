---
section: Changed
---
- **Breaking (API):** `oce-api` and `oce-cxf` preserve imported root and child port IRIs
  and unlinked declarations on export. Invalid `urn:oce:semantic-records` or loss of an
  annotated subject or target now refuses the operation (#1085).
