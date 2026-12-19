---
section: Changed
---
- **Breaking (format):** an `oce/bind/v1` request identifies each source by repository path and
  SHA-256 digest alone: a `sources` row is `[id, path, digest]`. `oce-bind` and `oce bind` refuse
  a row that still carries the 40-hex commit as `invalid-request`/`malformed` (#1237).
