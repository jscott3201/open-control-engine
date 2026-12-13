---
section: Migration notes
---
- If you call `oce-author`’s `emit` or `emit_validated` or run `oce emit --namespace`
  with a long custom namespace or root prefix, shorten the namespace, prefix or names
  so each qualified identity fits in 512 bytes. Count the namespace, root prefix,
  sequence name, local name, any block member and separating dots (#1008).
