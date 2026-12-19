---
section: Migration notes
---
- Drop the commit from every `sources` row of an `oce/bind/v1` request (#1237): write
  `[id, path, digest]` for `[id, commit, path, digest]`, keeping the id, path and digest. Rebuild
  stored requests once, then bind again before preparing a plan, since `prepare` needs the exact
  request bytes. Decisions and reports for the same sources do not change.
