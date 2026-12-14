---
section: Changed
---
- **CLI:** `oce verify --commission` marks gaps with `nan` in Real error and `--bounds`
  CSVs. Gapped bounds stop at eligible span edges; a step's left limit can precede
  a gap marker at the same time (#745).
