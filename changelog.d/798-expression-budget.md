---
section: Fixed
---
- **Breaking (API):** `oce-cxf` and `oce-api` now charge each expression parse
  one unit per UTF-8 source byte against the existing 2^26-unit document budget.
  Repeated parsing can now refuse a load before lexing (#798).
