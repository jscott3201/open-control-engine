---
section: Added
---
- `oce_blocks::class_identity_hash` returns the hash a content id records for a block's class
  (`ClassIdentityHash`), and `oce_blocks::catalog()` publishes it as
  `CatalogEntry::identity_hash`, so an id can be rebuilt from the catalog and the document
  (#1234).
