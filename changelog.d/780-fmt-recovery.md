---
section: Fixed
---
- **CLI:** On Linux and macOS with exchange support, `oce fmt --write` attempts one rollback
  on mismatch. Formatted text can be visible on failure. Uncertain writes name the destination
  and recovery sibling. Other Unix filesystems retain check then rename (#780).
