---
section: Migration notes
---
- **Breaking (format):** Engine 0.11.0 refuses 0.10.0 blobs and state snapshots with
  `EngineVersionMismatch`. Recompile from source and start with fresh state. Format
  revisions stay at 1. Revalidate CXF and vector inputs. Keep bare integers within `i64` and, for a Real,
  within ±2^53. Write a decimal or exponent only if binary64 rounding is intended.
  Use `-0.0` for negative zero; bare `-0` now gives positive zero on a Real. Recheck
  model IDs and regenerate affected verification receipts (#719).
