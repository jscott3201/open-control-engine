---
section: Fixed
---
- **Breaking (API):** `oce-api` and `oce-cxf` reject modeled CXF keys with stray punctuation, keyword markers or malformed authorities, and non-ASCII local names in S231 and QUDT schema namespaces. `oce-author` escapes those local names in unknown-key errors (#858).
