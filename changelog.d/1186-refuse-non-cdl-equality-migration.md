---
section: Migration notes
---
- A document that compares a Boolean, String or Real with `==` or `<>` no longer loads (#1186).
  Write `a == b` on Booleans as `(a and b) or (not a and not b)`; write a Real equality as two
  orderings (`x >= v and x <= v`) or a tolerance you choose (`abs(x - v) <= tol`). `n / 2 == 1`
  compares a Real, since `/` yields one: use `div(n, 2) == 1`. A mixed Integer and Real pair is
  refused too.
