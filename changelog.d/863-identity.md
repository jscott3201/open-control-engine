---
section: Fixed
---
- **Breaking (API):** `oce-cxf` and `oce-api` no longer substitute whole terms for identities.
  Quantity IRIs expand prefixes. Context directives, keyword redefinitions, term names starting
  or ending in `:` and multiple instance types are refused (#863).
