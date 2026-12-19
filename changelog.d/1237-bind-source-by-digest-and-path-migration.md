---
section: Migration notes
---
- Drop the second member, the commit, from every `sources` row of an `oce/bind/v1` request
  (#1237): `[id, commit, path, digest]` becomes `[id, path, digest]`. Keep the path: it is only
  checked for being nonempty, so a commit left in its place reads as a path. Rebuild stored
  requests once, then bind again before preparing a plan, since `prepare` needs the exact request
  bytes. Decisions and reports for the same sources do not change.
