---
section: Migration notes
---
- Re-issue every stored content id and receipt once (#1234): run `oce id` on each document and
  `oce verify` on each vector set, recompile blobs, and re-stamp registry bundles. An earlier id
  has the same form and no longer matches: `ContentIdMismatch`, or `graph-id-mismatch` from
  `oce fetch` for a bundle stamped by an earlier engine. Outputs and state do not change.
