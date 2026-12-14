---
section: Fixed
---
- **Breaking (API):** `oce-cxf` and `oce-api` check S231 typing slots, node kinds and
  unambiguous port directions even on disabled listings. **CLI:** `oce check` reports
  these errors too. Connector inference now requires an exact expanded S231 type (#638).
