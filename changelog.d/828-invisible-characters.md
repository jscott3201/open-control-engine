---
section: Fixed
---
- **Breaking (API):** `oce-api`, `oce-cxf` and `oce-author` reject default-ignorable characters and non-ASCII separators alongside format and control characters in CXF property keys, typing tokens and terms. `is_cxf_invisible` exposes the shared Unicode 17 policy (#828).
