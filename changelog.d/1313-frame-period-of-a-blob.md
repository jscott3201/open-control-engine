---
section: Added
---
- `from_blob_declared` on `Executable` and `CheckedExecutable` refuses a blob compiled for another
  frame period than the one asked for. Both executables, `oce_api::inspect_blob` and `oce-diff`'s
  blob comparison show the period a blob records (#1313).
