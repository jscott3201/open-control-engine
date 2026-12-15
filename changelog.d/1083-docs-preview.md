---
section: Changed
---
- CI now verifies the production guide and public Rust reference together on
  documentation and code changes and before release promotion. Reproduce the
  read-only check with `bash .agents/gate.sh preview` on a clean commit (#1083).
