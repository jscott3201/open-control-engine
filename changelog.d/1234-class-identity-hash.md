---
section: Added
---
- `oce_blocks::class_identity_hash` returns the hash a content id records for a block's class:
  the class signature record without the state length, the state-contract revision and the
  target-bound flag. `class_signature_hash` is unchanged and is still what a blob is checked
  against (#1234).
