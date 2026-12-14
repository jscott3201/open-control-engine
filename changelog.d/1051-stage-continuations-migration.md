---
section: Migration notes
---
- Revalidate saved `Stage` continuations, including recoverable middle-stage
  latches. Use a trusted valid same-version state with its matching input
  position or follow your host's fresh-start procedure. Do not edit state.
  Choose a clock that resolves the hold. Direct capture failure leaves the
  engine runnable; failed scheduled capture keeps the attempted row and
  requires a new replay (#1051).
