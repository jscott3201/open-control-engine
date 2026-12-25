---
section: Changed
---
- **Breaking (format):** A state snapshot holds the state and a SHA-256 of its program instead of the
  program's names. The 213-block controller's takes 4 KB, not 381 KB. A snapshot in the earlier
  layout is refused (#1261).
