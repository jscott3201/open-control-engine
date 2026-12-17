---
section: Migration notes
---
- If a host matches guard refusals by code, read `conditional-guard-unknown-parameter` where an
  unknown name sits in a relation, arithmetic, a function call or the right of `==`; it was
  `conditional-guard-unsupported`. Expect one finding per occurrence of the name, so
  `undefined == undefined` gives two. Guards CDL allows that were refused now load (#1156).
