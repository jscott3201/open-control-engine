---
section: Migration notes
---
- A document that compares a Boolean, String or Real with `==` or `<>`, or two enumeration
  types, no longer loads (#1186, #1192). Write Boolean `a == b` as
  `(a and b) or (not a and not b)`; Real `x == v` as `x >= v and x <= v`, or a tolerance you
  choose; `n / 2 == 1` as `n == 2`, not `div(n, 2) == 1`, which holds for 3. Two enumeration
  types never compared equal: write `false` for `==` and `true` for `<>`, or compare one type.
