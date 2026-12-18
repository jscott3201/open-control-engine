---
section: Migration notes
---
- A document that compares a Boolean, String or Real with `==` or `<>`, or two enumeration
  types, no longer loads (#1186, #1192). Write `a == b` on Booleans as
  `(a and b) or (not a and not b)`, and a Real `x == v` as `x >= v and x <= v`, or test a
  tolerance you choose. `n / 2 == 1` compares a Real: write `n == 2`, not `div(n, 2) == 1`,
  which also holds for 3.
